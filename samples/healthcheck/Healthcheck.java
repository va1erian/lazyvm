import java.util.concurrent.TimeUnit;
import lazy.msg.MessengerException;
import lazy.os.Notification;
import lazy.os.Toast;
import lazy.os.Trace;
import org.lazyvm.healthwatch.status.v1.Status;
import org.lazyvm.healthwatch.status.v1.SummaryReply;

/**
 * The Java client of samples/siesta/healthwatch (plan-2 S10's gate, docs/os.md): it asks the
 * Siesta app for its summary through app.org.lazyvm.healthwatch.status, says what it heard in a
 * notification, and reports how the notification closed. LazyOS sessions read its trace lines.
 */
public class Healthcheck {
    /** How long healthwatch may take to start serving, in 100 ms tries. */
    static final int TRIES = 600;

    public static void main(String[] args) throws Exception {
        SummaryReply summary = ask();
        String text = summary.watched + " services, " + summary.failing + " not ok";
        Trace.pass("HEALTHCHECK:STATUS", text + (summary.names.isEmpty() ? "" : ": " + summary.names));
        Toast toast = Notification.info("Health check").body(text).timeout(3000).post()
            .toCompletableFuture().get(10, TimeUnit.SECONDS);
        Trace.pass("HEALTHCHECK:NOTIFY:POSTED", "id=" + toast.id());
        String reason = toast.whenClosed().toCompletableFuture().get(30, TimeUnit.SECONDS);
        Trace.pass("HEALTHCHECK:NOTIFY:CLOSED", reason);
    }

    /** The summary, once healthwatch serves it. */
    static SummaryReply ask() throws Exception {
        for (int i = 0; ; i++) {
            try {
                return Status.connect().summary().toCompletableFuture().get(5, TimeUnit.SECONDS);
            } catch (java.util.concurrent.ExecutionException e) {
                boolean absent = e.getCause() instanceof MessengerException
                    && ((MessengerException) e.getCause()).errno() == MessengerException.ENOENT;
                if (!absent || i == TRIES) {
                    Trace.fail("HEALTHCHECK:STATUS", String.valueOf(e.getCause()));
                    throw e;
                }
                Thread.sleep(100);
            }
        }
    }
}
