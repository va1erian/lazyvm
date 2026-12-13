package lazy.internal.msg;

import java.util.ArrayList;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.concurrent.Executor;

/**
 * Callback channels (MIDL's {@code Channel<I>}, docs/msg.md section 5). A client hands a call a
 * listener object; {@link #local} makes the end that carries it, whose events run the
 * listener's methods on the client's home. The service decodes that end into a generated remote
 * object whose methods send the events back ({@link #endpoint}).
 */
public final class Channels {
    /** Runs one received event on a listener: the generated {@code deliver} of its interface. */
    public interface Deliver {
        void deliver(Object listener, int method, WireReader args);
    }

    /** A channel's life, as a listener's {@code stopListening} and {@code whenStopped} see it. */
    public interface Link {
        /** Closes the channel; the other side sees it go. Closing twice does nothing. */
        void close();

        /** Completes when the channel closes, from either side. */
        CompletionStage<Void> closed();
    }

    /** Where a remote listener's events go, and the channel's life. */
    public interface Endpoint extends Link {
        /** Sends one event; {@code headerId} is the listener interface's id. Dropped once closed. */
        void send(long headerId, int method, WireWriter body);
    }

    /** The ends each client-side listener was handed on, for {@link #link}. */
    private static final Map<Object, List<Local>> HANDED = new IdentityHashMap<>();

    private Channels() {}

    /** The channel end to write for {@code listener}, whose events {@code deliver} runs. */
    public static Object local(Object listener, Deliver deliver) {
        Wire.need(listener, "listener");
        if (listener instanceof Remote) return new Forwarded(((Remote) listener).endpoint());
        Local end = new Local(listener, deliver, Calls.home());
        synchronized (HANDED) {
            HANDED.computeIfAbsent(listener, k -> new ArrayList<>()).add(end);
        }
        end.closed().thenRun(() -> forget(listener, end));
        return end;
    }

    /** The endpoint behind a decoded channel object, which the decoder now owns. */
    public static Endpoint endpoint(Object raw) {
        if (raw instanceof Claimable) ((Claimable) raw).claim();
        if (raw instanceof Endpoint) return (Endpoint) raw;
        throw Wire.malformed("not a channel end: " + raw);
    }

    /**
     * A channel end a transport brought with a request. One no decoder claims is closed once the
     * request was dispatched, so a service that ignores it cannot leak it.
     */
    interface Claimable {
        void claim();
    }

    /** Whether {@code end} is a listener's end that {@link #local} made in this process. */
    static boolean isLocal(Object end) {
        return end instanceof Local;
    }

    /** The end a forwarded remote listener stands for; {@code end} itself otherwise. */
    static Object unwrap(Object end) {
        return end instanceof Forwarded ? ((Forwarded) end).end : end;
    }

    /** Runs an event a transport received for the local end {@code end} on its listener's home. */
    static void receive(Object end, int method, byte[] body) {
        ((Local) end).receive(method, body);
    }

    /** Closes {@code end} if {@link #local} made it here; a forwarded remote end is left alone. */
    static void closeIfLocal(Object end) {
        if (end instanceof Local) ((Local) end).close();
    }

    /**
     * A listener's channel: a remote's own, or every channel a local listener was handed on. A
     * local listener with none open (never handed to a call, or all of them closed) has a channel
     * that is already closed, so {@code whenStopped} completes at once.
     */
    public static Link link(Object listener) {
        if (listener instanceof Remote) return ((Remote) listener).endpoint();
        List<Local> ends;
        synchronized (HANDED) {
            List<Local> list = HANDED.get(listener);
            ends = list == null ? new ArrayList<>() : new ArrayList<>(list);
        }
        if (listener == null) throw new NullPointerException("listener");
        return new Group(ends);
    }

    private static void forget(Object listener, Local end) {
        synchronized (HANDED) {
            List<Local> list = HANDED.get(listener);
            if (list != null && list.remove(end) && list.isEmpty()) HANDED.remove(listener);
        }
    }

    /** A generated remote listener: what it sends on. */
    public interface Remote {
        Endpoint endpoint();
    }

    /** A client's end of an in-process channel: it runs each event on the listener's home. */
    private static final class Local implements Endpoint {
        private final Object listener;
        private final Deliver deliver;
        private final Executor home;
        private final CompletableFuture<Void> closed = new CompletableFuture<>();

        Local(Object listener, Deliver deliver, Executor home) {
            this.listener = listener;
            this.deliver = deliver;
            this.home = home;
        }

        @Override
        public void send(long headerId, int method, WireWriter body) {
            run(method, body.toBytes(), body.objects());
        }

        /** An event that came over a transport's channel, with no objects. */
        void receive(int method, byte[] body) {
            run(method, body, java.util.Collections.emptyList());
        }

        private void run(int method, byte[] bytes, List<Object> objects) {
            if (closed.isDone()) return;
            home.execute(() -> {
                if (closed.isDone()) return;
                try {
                    deliver.deliver(listener, method, new WireReader(bytes, objects));
                } catch (Wire.Failure f) {
                    System.err.println("lazy.msg: an event does not read: " + f.getMessage());
                }
            });
        }

        @Override
        public void close() {
            closed.complete(null);
        }

        @Override
        public CompletionStage<Void> closed() {
            return closed;
        }
    }

    /**
     * A received channel end handed on in another call. It is the same channel, but this call
     * did not make it, so a failed call does not close it ({@link #closeIfLocal}).
     */
    private static final class Forwarded implements Endpoint {
        private final Endpoint end;

        Forwarded(Endpoint end) {
            this.end = end;
        }

        @Override
        public void send(long headerId, int method, WireWriter body) {
            end.send(headerId, method, body);
        }

        @Override
        public void close() {
            end.close();
        }

        @Override
        public CompletionStage<Void> closed() {
            return end.closed();
        }
    }

    /** Several channels of one listener, closed together. */
    private static final class Group implements Link {
        private final List<Local> ends;
        private final CompletableFuture<Void> all;

        Group(List<Local> ends) {
            this.ends = ends;
            CompletableFuture<?>[] each = new CompletableFuture<?>[ends.size()];
            for (int i = 0; i < each.length; i++) each[i] = ends.get(i).closed.toCompletableFuture();
            this.all = CompletableFuture.allOf(each);
        }

        @Override
        public void close() {
            for (Local end : ends) end.close();
        }

        @Override
        public CompletionStage<Void> closed() {
            return all;
        }
    }
}
