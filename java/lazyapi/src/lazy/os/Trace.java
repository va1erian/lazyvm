package lazy.os;

import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import lazy.internal.os.Layout;

/**
 * Evidence lines, the ones LazyOS's harnesses and session scripts wait for (docs/os.md, "Trace"):
 * {@code Trace.pass("WRITER:SAVE")} writes {@code WRITER:SAVE:PASS}. On LazyOS a line goes to the
 * console in one write, as LazyOS's own trace API writes it, so another program's output cannot
 * tear it; where there is no console (another system, or an app LazyOS confines) it goes to
 * standard output.
 */
public final class Trace {
    private static OutputStream console;
    private static boolean opened;

    private Trace() {}

    /** {@code STAGE:PASS}. */
    public static void pass(String stage) {
        write(stage, "PASS", null);
    }

    /** {@code STAGE:PASS:detail}. */
    public static void pass(String stage, String detail) {
        write(stage, "PASS", detail);
    }

    /** {@code STAGE:FAIL:detail}. */
    public static void fail(String stage, String detail) {
        write(stage, "FAIL", detail);
    }

    private static void write(String stage, String verdict, String detail) {
        checkStage(stage);
        StringBuilder line = new StringBuilder(stage).append(':').append(verdict);
        if (detail != null) line.append(':').append(oneLine(detail));
        line.append('\n');
        byte[] bytes = line.toString().getBytes(StandardCharsets.UTF_8);
        synchronized (Trace.class) {
            OutputStream out = console();
            if (out != null) {
                try {
                    out.write(bytes);
                    return;
                } catch (IOException e) {
                    console = null;  // gone: the rest go to standard output
                }
            }
            PrintStream stdout = System.out;
            stdout.write(bytes, 0, bytes.length);
            stdout.flush();
        }
    }

    /** A stage is upper-case words of letters, digits and {@code _} joined by {@code :}. */
    private static void checkStage(String stage) {
        if (stage == null || stage.isEmpty() || stage.startsWith(":") || stage.endsWith(":")
                || stage.contains("::")) {
            throw new IllegalArgumentException("a trace stage is NAME or NAME:STEP: " + stage);
        }
        for (int i = 0; i < stage.length(); i++) {
            char c = stage.charAt(i);
            boolean ok = (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '_' || c == ':';
            if (!ok) throw new IllegalArgumentException("a trace stage is upper case: " + stage);
        }
    }

    /** The detail on one line: a control character becomes a space. */
    private static String oneLine(String detail) {
        StringBuilder b = new StringBuilder(detail.length());
        for (int i = 0; i < detail.length(); i++) {
            char c = detail.charAt(i);
            b.append(c < ' ' || c == 0x7f ? ' ' : c);
        }
        return b.toString();
    }

    private static OutputStream console() {
        if (!opened) {
            opened = true;
            String path = Layout.place(Layout.CONSOLE);
            if (path != null) {
                try {
                    console = new FileOutputStream(path);
                } catch (IOException e) {
                    console = null;  // a confined app may not open it
                }
            }
        }
        return console;
    }
}
