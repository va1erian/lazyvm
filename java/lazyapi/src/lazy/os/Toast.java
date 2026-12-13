package lazy.os;

import java.util.List;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.function.Consumer;

/**
 * A posted {@link Notification}. Its handlers run on the home of the thread that posted the
 * first notification of the program, one at a time.
 */
public final class Toast {
    private final long id;
    private final List<String> actions;
    private final CompletableFuture<String> closed = new CompletableFuture<>();
    private volatile Runnable onClick;
    private volatile Consumer<String> onAction;

    Toast(long id, List<String> actions) {
        this.id = id;
        this.actions = actions;
    }

    /** The shell's number for it. */
    public long id() {
        return id;
    }

    /** Runs {@code handler} when the user clicks the toast. */
    public Toast onClick(Runnable handler) {
        this.onClick = handler;
        return this;
    }

    /** Tells {@code handler} the label of each button the user presses. */
    public Toast onAction(Consumer<String> handler) {
        this.onAction = handler;
        return this;
    }

    /** Takes it off the screen. */
    public CompletionStage<Void> close() {
        return Toasts.close(id);
    }

    /**
     * Completes when it is gone, with why: {@code user}, {@code timeout}, {@code replaced},
     * {@code sender} (closed by {@link #close}), {@code restart} or {@code muted}.
     */
    public CompletionStage<String> whenClosed() {
        return closed;
    }

    void clicked() {
        Runnable h = onClick;
        if (h != null) h.run();
    }

    void pressed(long action) {
        Consumer<String> h = onAction;
        if (h != null && action >= 1 && action <= actions.size()) h.accept(actions.get((int) action - 1));
    }

    void gone(String reason) {
        closed.complete(reason);
    }
}
