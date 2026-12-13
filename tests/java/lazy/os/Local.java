package lazy.os;

import java.io.File;

/**
 * The parts of lazy.os that need no service (docs/os.md): the folders, by how they relate to the
 * home (whose path differs per machine, and which LazyVM's LazyOS test boot, no login session,
 * does not have), the app id rules, and trace lines, which go to standard output where the VM
 * installed no console (here, and the plain `lazyvm` on LazyOS).
 */
public class Local {
    /** The desktop and app data sit under the home, or all three are refused together. */
    static boolean foldersFollowHome() {
        String home;
        try {
            home = Dirs.home();
        } catch (IllegalStateException e) {
            return refused(() -> Dirs.desktop()) && refused(() -> Dirs.appData("os.lazy.demo"));
        }
        String data = new File(new File(home, ".apps"), "os.lazy.demo").getPath();
        return Dirs.desktop().equals(new File(home, "Desktop").getPath())
            && Dirs.appData("os.lazy.demo").equals(data);
    }

    static boolean refused(java.util.function.Supplier<String> folder) {
        try {
            folder.get();
            return false;
        } catch (IllegalStateException e) {
            return true;
        }
    }

    public static void main(String[] args) {
        System.out.println("folders follow the home: " + foldersFollowHome());
        System.out.println("temp set: " + !Dirs.temp().isEmpty());
        for (String bad : new String[] {"", ".", "..", "a/b", "a\\b", "café", null}) {
            try {
                Dirs.appData(bad);
                System.out.println("appData(" + bad + ") accepted");
            } catch (IllegalArgumentException e) {
                System.out.println("refused: " + e.getMessage());
            }
        }

        Trace.pass("LAZYOS:LOCAL");
        Trace.pass("LAZYOS:LOCAL", "détail\nsecond line\tand a tab");
        Trace.fail("LAZYOS:LOCAL", "why");
        for (String bad : new String[] {"lower", "A::B", ":A", "A:", "", "A B"}) {
            try {
                Trace.pass(bad);
                System.out.println("stage " + bad + " accepted");
            } catch (IllegalArgumentException e) {
                System.out.println("refused: " + e.getMessage());
            }
        }
    }
}
