import lazy.os.Trace;
import lazy.ui.Ui;

import static lazy.ui.Ui.*;

/**
 * The window of LazyOS's jar runner (`os.lazy.jarrun`, docs/os.md). The runner jar's manifest
 * says {@code LazyVM-Run: argument}, so opening a {@code .jar} file with it runs that jar
 * instead; this class runs only when it is started with no jar, from the start menu, and says
 * how it is used.
 */
public final class Jarrun {
    public static void main(String[] args) {
        String given = args.length > 0 && !args[0].startsWith("attempt=") ? args[0] : null;
        String why = given == null
                ? "Open a .jar file from Files to run it on LazyVM."
                : given + " is not a .jar file.";
        Ui.later(() -> Trace.pass("JARRUN:UP", given == null ? "no jar" : "not a jar"));
        Ui.run(window("Run with LazyVM", 520, 150).content(
            column().padding(16).gap(10).add(
                label(why),
                label("It runs with the runner's own rights: a window, the keyboard and the mouse."),
                button("Close").onClick(Ui::quit))));
    }
}
