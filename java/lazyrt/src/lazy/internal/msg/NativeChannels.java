package lazy.internal.msg;

import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import lazy.internal.Reactor;

/**
 * Channel objects on LazyOS (docs/msg.md section 5), for {@link NativeBroker}. A listener a call
 * carries gets a channel pair: this process keeps one end and listens to it, one event at a time,
 * and the call moves the other to the service. A channel end a request brings becomes a {@link
 * Received}: its events go out through the reactor, and its hang-up is the client going away.
 * Buffers are not carried on LazyOS.
 */
final class NativeChannels {
    /** What a request brought in place of a buffer: it decodes as no buffer at all (EINVAL). */
    static final Object NO_BUFFER = new Object() {
        @Override
        public String toString() {
            return "a buffer (lazy.msg carries none on LazyOS)";
        }
    };

    /** The kept end of each local listener end a call carried. */
    private static final Map<Object, Long> KEPT = new IdentityHashMap<>();

    private NativeChannels() {}

    /**
     * The handles {@code objects} name for the transport: a local listener's kept end (made now,
     * the first time) or a received end. Fails with ENOSYS for a buffer and with the errno of a
     * pair that could not be made.
     */
    static long[] handles(List<Object> objects) {
        long[] handles = new long[objects.size()];
        for (int i = 0; i < handles.length; i++) {
            Object end = Listeners.unwrap(objects.get(i));
            if (end instanceof Received) {
                handles[i] = ((Received) end).handle;
            } else if (Listeners.isLocal(end)) {
                handles[i] = kept(end);
            } else {
                throw new Wire.Failure(Errno.ENOSYS, "lazy.msg carries no buffers on LazyOS");
            }
        }
        return handles;
    }

    /** The call carrying {@code objects} was queued: the received ends in it moved to its peer. */
    static void moved(List<Object> objects) {
        for (Object o : objects) {
            Object end = Listeners.unwrap(o);
            if (end instanceof Received) ((Received) end).moved();
        }
    }

    private static long kept(Object local) {
        synchronized (KEPT) {
            Long handle = KEPT.get(local);
            if (handle != null) return handle;
        }
        long handle;
        try {
            handle = Reactor.pair();
        } catch (IOException e) {
            throw new Wire.Failure(Errno.EIO, e.getMessage());
        }
        if (handle < 0) throw new Wire.Failure((int) -handle, Errno.text((int) -handle));
        synchronized (KEPT) {
            KEPT.put(local, handle);
        }
        Listeners.Endpoint end = (Listeners.Endpoint) local;
        end.closed().thenRun(() -> forget(local, handle));
        listen(local, handle);
        return handle;
    }

    /** One event at a time; the hang-up, or this end's own close, ends the listener's channel. */
    private static void listen(Object local, long handle) {
        Reactor.listen(handle).whenComplete((answer, failure) -> {
            if (failure != null || answer.length < 13 || answer[0] != 0) {
                ((Listeners.Endpoint) local).close();
                return;
            }
            ByteBuffer in = ByteBuffer.wrap(answer, 1, answer.length - 1).order(ByteOrder.LITTLE_ENDIAN);
            in.getLong(); // The interface: the listener's generated deliver knows its own methods.
            int method = in.getInt();
            byte[] body = new byte[in.remaining()];
            in.get(body);
            Listeners.receive(local, method, body);
            listen(local, handle);
        });
    }

    private static void forget(Object local, long handle) {
        synchronized (KEPT) {
            if (KEPT.remove(local) == null) return;
        }
        close(handle);
    }

    private static void close(long handle) {
        try {
            Reactor.closeChannel(handle);
        } catch (IOException e) {
            // The end goes with the process at the latest.
        }
    }

    /**
     * A channel end a request brought: the service's side of a client's listener. Its events go
     * out as {@code oneway}s; {@link #closed} completes when the client goes away, which the
     * reactor watches for only once someone asks.
     */
    static final class Received implements Listeners.Endpoint, Listeners.Claimable {
        final long handle;
        private final CompletableFuture<Void> closed = new CompletableFuture<>();
        private boolean claimed, watched, gone;

        Received(long handle) {
            this.handle = handle;
        }

        @Override
        public synchronized void claim() {
            claimed = true;
        }

        /** Closes it unless a decoder claimed it. */
        void releaseUnclaimed() {
            boolean drop;
            synchronized (this) {
                drop = !claimed;
            }
            if (drop) close();
        }

        @Override
        public void send(long headerId, int method, WireWriter body) {
            synchronized (this) {
                if (gone) return;
            }
            if (!body.objects().isEmpty()) {
                System.err.println("lazy.msg: an event with objects is not sent on LazyOS");
                return;
            }
            Reactor.emit(handle, headerId, method, body.toBytes()).whenComplete((answer, failure) -> {
                if (failure != null || answer.length < 1 || answer[0] != 0) close();
            });
        }

        @Override
        public void close() {
            synchronized (this) {
                if (gone) return;
                gone = true;
            }
            NativeChannels.close(handle);
            closed.complete(null);
        }

        /** It went to another process with a call: the handle is no longer ours to close. */
        void moved() {
            synchronized (this) {
                gone = true;
            }
        }

        @Override
        public CompletionStage<Void> closed() {
            boolean watch;
            synchronized (this) {
                watch = !watched && !gone;
                watched = true;
            }
            if (watch) {
                // Only a hang-up (or a slot refused) ends this listen: what a client sends on its
                // listener's channel is dropped by the reactor.
                Reactor.listen(handle).whenComplete((answer, failure) -> {
                    if (answer != null && answer.length == 6 && answer[0] == 1 && answer[1] == Errno.ENOSPC) {
                        System.err.println("lazy.msg: no wait slot left to watch a listener's channel");
                        return;
                    }
                    close();
                });
            }
            return closed;
        }
    }
}
