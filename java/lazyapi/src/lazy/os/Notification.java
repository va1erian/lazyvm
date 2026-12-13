package lazy.os;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CompletionStage;
import os.lazy.notify.v1.Action;
import os.lazy.notify.v1.Level;
import os.lazy.notify.v1.NotifyArgs;

/**
 * A desktop notification to post (docs/os.md, "Notifications"), shown by LazyOS's shell as a
 * toast: {@code await Notification.error("Save failed").body(reason).action("Retry").post()}.
 * The shell decides who may post: an app LazyOS started in the user's session, whose package
 * lists {@code os.lazy.notify.v1}.
 */
public final class Notification {
    private final Level level;
    private final String title;
    private String body = "";
    private final List<String> actions = new ArrayList<>();
    private Long timeout;
    private Long progress;

    private Notification(Level level, String title) {
        if (title == null) throw new NullPointerException("title");
        this.level = level;
        this.title = title;
    }

    public static Notification info(String title) {
        return new Notification(Level.INFO, title);
    }

    public static Notification success(String title) {
        return new Notification(Level.SUCCESS, title);
    }

    public static Notification warn(String title) {
        return new Notification(Level.WARN, title);
    }

    public static Notification error(String title) {
        return new Notification(Level.ERROR, title);
    }

    /** The text under the title. */
    public Notification body(String body) {
        if (body == null) throw new NullPointerException("body");
        this.body = body;
        return this;
    }

    /** A button; {@link Toast#onAction} is told its label when it is pressed. */
    public Notification action(String label) {
        if (label == null) throw new NullPointerException("label");
        actions.add(label);
        return this;
    }

    /** Closes the toast after {@code millis}; the shell's own default otherwise. */
    public Notification timeout(long millis) {
        if (millis <= 0) throw new IllegalArgumentException("timeout " + millis);
        this.timeout = millis;
        return this;
    }

    /** A progress bar at {@code percent}, 0 to 100. */
    public Notification progress(int percent) {
        if (percent < 0 || percent > 100) throw new IllegalArgumentException("progress " + percent);
        this.progress = (long) percent;
        return this;
    }

    /**
     * Posts it; the stage completes with the toast once the shell shows it, and fails with a
     * {@link lazy.msg.MessengerException} when the shell refuses ({@code EACCES}) or is absent.
     */
    public CompletionStage<Toast> post() {
        List<Action> buttons = new ArrayList<>();
        for (int i = 0; i < actions.size(); i++) {
            buttons.add(new Action().id(i + 1).label(actions.get(i)));
        }
        NotifyArgs args = new NotifyArgs().level(level).title(title).body(body).actions(buttons)
                .timeout(timeout).progress(progress);
        return Toasts.post(args, new ArrayList<>(actions));
    }
}
