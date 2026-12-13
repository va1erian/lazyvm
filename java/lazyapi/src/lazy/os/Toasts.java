package lazy.os;

import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.CompletionStage;
import java.util.concurrent.ConcurrentHashMap;
import os.lazy.notify.events.v1.EventsListener;
import os.lazy.notify.v1.CloseReason;
import os.lazy.notify.v1.Notify;
import os.lazy.notify.v1.NotifyArgs;

/**
 * The program's toasts: one listener on the shell, registered with the first post, routes each
 * event to its {@link Toast}. If the shell drops the listener (it restarted), the toasts it knew
 * close with {@code restart} and the next post listens again.
 */
final class Toasts {
    private static final Map<Long, Toast> LIVE = new ConcurrentHashMap<>();
    private static CompletionStage<Void> listening;

    private Toasts() {}

    static CompletionStage<Toast> post(NotifyArgs args, List<String> actions) {
        Notify shell = Notify.connect();
        return listen(shell).thenCompose(v -> shell.notify(args)).thenApply(id -> {
            Toast toast = new Toast(id, actions);
            LIVE.put(id, toast);
            return toast;
        });
    }

    static CompletionStage<Void> close(long id) {
        return Notify.connect().close(id);
    }

    private static synchronized CompletionStage<Void> listen(Notify shell) {
        if (listening == null) {
            Listener listener = new Listener();
            CompletionStage<Void> stage = shell.listen(listener);
            listening = stage;
            stage.whenComplete((v, failure) -> {
                if (failure != null) forget(stage);
            });
            listener.whenStopped().thenRun(() -> {
                forget(stage);
                for (Toast t : LIVE.values()) t.gone("restart");
                LIVE.clear();
            });
        }
        return listening;
    }

    /** The next post listens again, unless a newer listen already took this one's place. */
    private static synchronized void forget(CompletionStage<Void> stage) {
        if (listening == stage) listening = null;
    }

    private static final class Listener implements EventsListener {
        @Override
        public void activated(long id) {
            Toast t = LIVE.get(id);
            if (t != null) t.clicked();
        }

        @Override
        public void actionInvoked(long id, long action) {
            Toast t = LIVE.get(id);
            if (t != null) t.pressed(action);
        }

        @Override
        public void closed(long id, long reason) {
            Toast t = LIVE.remove(id);
            if (t != null) t.gone(reasonName(reason));
        }
    }

    static String reasonName(long reason) {
        CloseReason[] all = CloseReason.values();
        return reason >= 0 && reason < all.length ? all[(int) reason].name().toLowerCase(Locale.ROOT) : "unknown";
    }
}
