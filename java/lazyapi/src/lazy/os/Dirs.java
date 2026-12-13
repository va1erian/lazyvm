package lazy.os;

import java.io.File;
import lazy.internal.os.Layout;

/**
 * The user's well-known folders (docs/os.md, "Dirs"). On LazyOS they follow LazyOS's layout: the
 * home from {@code HOME}, which LazyOS sets for every app it starts in a session; the desktop
 * and each app's data folder under it; {@code /tmp}. Elsewhere the home is {@code user.home},
 * the data folder the same shape under it, and temp {@code java.io.tmpdir}. Nothing is created:
 * a program makes a folder it writes to.
 */
public final class Dirs {
    private Dirs() {}

    /**
     * The user's home folder.
     *
     * @throws IllegalStateException when the program has none: on LazyOS, one started outside a
     *     login session (no {@code HOME}); a home made up here would put files where no user looks
     */
    public static String home() {
        String home = System.getenv("HOME");
        if (home == null || home.isEmpty()) home = System.getProperty("user.home");
        if (home == null || home.isEmpty()) {
            throw new IllegalStateException("no home folder: HOME is not set");
        }
        return home;
    }

    /** The user's desktop; {@link #home()} says when there is none. */
    public static String desktop() {
        return join(home(), or(Layout.place(Layout.DESKTOP), "Desktop"));
    }

    /** The folder for temporary files. */
    public static String temp() {
        return or(Layout.place(Layout.TEMP), System.getProperty("java.io.tmpdir"));
    }

    /**
     * The data folder of the app {@code app} (its package id, such as {@code os.lazy.writerj}).
     *
     * @throws IllegalArgumentException when {@code app} is not one name of letters, digits,
     *     {@code .}, {@code -} and {@code _}
     */
    public static String appData(String app) {
        checkApp(app);
        return join(join(home(), or(Layout.place(Layout.APP_DATA), ".apps")), app);
    }

    private static void checkApp(String app) {
        if (app == null || app.isEmpty() || app.equals(".") || app.equals("..")) {
            throw new IllegalArgumentException("not an app id: " + app);
        }
        for (int i = 0; i < app.length(); i++) {
            char c = app.charAt(i);
            boolean ok = Character.isLetterOrDigit(c) || c == '.' || c == '-' || c == '_';
            if (!ok || c > 0x7f) throw new IllegalArgumentException("not an app id: " + app);
        }
    }

    private static String join(String parent, String child) {
        return new File(parent, child).getPath();
    }

    private static String or(String value, String otherwise) {
        return value != null ? value : otherwise;
    }
}
