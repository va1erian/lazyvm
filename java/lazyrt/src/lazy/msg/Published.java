package lazy.msg;

/**
 * A service a program published (docs/msg.md section 5). It is answered until {@link #stop}, the
 * end of the program, or, when it was published on the UI thread, the return of {@code Ui.run}.
 */
public interface Published {
    /** The name it is published under. */
    String name();

    /** Withdraws it; calls in flight fail with EPIPE. Stopping twice does nothing. */
    void stop();
}
