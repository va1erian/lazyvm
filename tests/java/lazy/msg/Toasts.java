// NEEDS: msg
package lazy.msg;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutionException;
import os.lazy.notify.events.v1.EventsListener;
import os.lazy.notify.v1.Notify;
import os.lazy.notify.v1.NotifyArgs;
import os.lazy.notify.v1.NotifyServer;

/**
 * Callback channels through an interface LazyOS declares (docs/msg.md section 5): a service of
 * os.lazy.notify.v1 served under an app name, whose Listen carries a Channel. Events arrive in
 * order on the client's home; the service sees the client close its listener; the client sees
 * the service close it; and a Listen that reaches no service closes the listener's channel.
 * Events covers the same on app.test.demo.v1, on the loopback broker only: LazyOS lets a request
 * carry a channel only when its IDL is LazyOS's own.
 */
public class Toasts {
    static final String NAME = "app.test.notify";

    /** Sends each listener an Activated and a Closed for every toast. */
    static final class Shell implements NotifyServer {
        final List<EventsListener> listeners = new ArrayList<>();
        final CompletableFuture<Void> left = new CompletableFuture<>();
        long next = 1;

        @Override
        public CompletionStage<Long> notify(NotifyArgs args) {
            long id = next++;
            for (EventsListener l : listeners) {
                l.activated(id);
                l.closed(id, 2);
            }
            return CompletableFuture.completedFuture(id);
        }

        @Override
        public CompletionStage<Void> close(long id) {
            // Each close takes its listener out of the list, so close a copy's.
            for (EventsListener l : new ArrayList<>(listeners)) Peer.of(l).close();
            return CompletableFuture.completedFuture(null);
        }

        @Override
        public CompletionStage<Void> listen(EventsListener events) {
            listeners.add(events);
            Peer.of(events).closed().thenRun(() -> {
                listeners.remove(events);
                left.complete(null);
            });
            return CompletableFuture.completedFuture(null);
        }
    }

    static final class Printer implements EventsListener {
        final CountDownLatch seen;

        Printer(int events) {
            seen = new CountDownLatch(events);
        }

        @Override
        public void activated(long id) {
            System.out.println("activated " + id);
            seen.countDown();
        }

        @Override
        public void closed(long id, long reason) {
            System.out.println("closed " + id + " reason " + reason);
            seen.countDown();
        }
    }

    public static void main(String[] args) throws Exception {
        Shell shell = new Shell();
        Registration reg = Notify.serve(NAME, shell);
        Notify notify = Notify.connect(NAME);

        Printer first = new Printer(4);
        notify.listen(first).toCompletableFuture().get();
        long one = notify.notify(new NotifyArgs().title("one")).toCompletableFuture().get();
        long two = notify.notify(new NotifyArgs().title("two")).toCompletableFuture().get();
        // Events and replies travel apart, so the ids are printed once every event ran.
        first.seen.await();
        System.out.println("toasts " + one + " and " + two);
        Peer.of(first).close();
        shell.left.get();
        System.out.println("the service saw the listener go; listeners left: " + shell.listeners.size());

        Printer second = new Printer(0);
        notify.listen(second).toCompletableFuture().get();
        CompletionStage<Void> closed = Peer.of(second).closed();
        notify.close(0).toCompletableFuture().get();
        closed.toCompletableFuture().get();
        System.out.println("the client saw the service close its listener");

        EventsListener lost = new EventsListener() {};
        try {
            Notify.connect("app.nobody.notify").listen(lost).toCompletableFuture().get();
        } catch (ExecutionException e) {
            System.out.println("listen with no service: " + e.getCause().getMessage());
        }
        try {
            Peer.of(lost);
            System.out.println("its channel is still open");
        } catch (IllegalArgumentException e) {
            System.out.println("its channel was closed");
        }
        reg.close();
    }
}
