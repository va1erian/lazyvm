package lazy.internal.os;

/**
 * The system's well-known places, as the VM's platform layer reports them: LazyOS's `lazyvm-ui`
 * installs its own (from LazyOS's `fhs` crate), other systems none, and then {@code lazy.os}
 * uses the Java system properties.
 */
public final class Layout {
    /** The console an evidence line is written to, one write per line. */
    public static final int CONSOLE = 0;
    /** The directory for temporary files. */
    public static final int TEMP = 1;
    /** The folder under a home that holds each app's data. */
    public static final int APP_DATA = 2;
    /** The folder under a home that is the desktop. */
    public static final int DESKTOP = 3;

    private Layout() {}

    /** {@code place} on this system, or null when the system installed no layout. */
    public static String place(int place) {
        return place0(place);
    }

    private static native String place0(int place);
}
