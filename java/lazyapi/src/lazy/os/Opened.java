package lazy.os;

/** What {@link Open#file} did: the app chosen for the file's type, and whether it started. */
public final class Opened {
    private final String app;
    private final String type;
    private final boolean launched;

    Opened(String app, String type, boolean launched) {
        this.app = app;
        this.type = type;
        this.launched = launched;
    }

    /** The app's id, such as {@code os.lazy.writer}. */
    public String app() {
        return app;
    }

    /** The file's MIME type. */
    public String type() {
        return type;
    }

    /**
     * Whether LazyOS started the app; false when the session cannot launch apps (no {@code
     * init}), in which case the request was still announced on {@code system/events/open/<app>}.
     */
    public boolean launched() {
        return launched;
    }

    @Override
    public String toString() {
        return app + " (" + type + (launched ? ", launched)" : ", not launched)");
    }
}
