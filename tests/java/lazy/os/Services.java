// NEEDS: lazyos-msg
package lazy.os;

import java.io.FileOutputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.ExecutionException;
import lazy.msg.MessengerException;

/**
 * lazy.os against LazyOS's own services, inside LazyOS (docs/os.md): the folders of LazyOS's
 * layout (no home outside a login session), text through the clipboard service (`clipboardd`),
 * and a file's type and app through the file-type registry (`mimed`), which reports `launched`
 * false in a boot with no `init`. The trace line goes to the console, so the run prints only that
 * it was written.
 */
public class Services {
    public static void main(String[] args) throws Exception {
        // LazyVM's test boot is no login session, so there is no home to name.
        try {
            System.out.println("home: " + Dirs.home());
        } catch (IllegalStateException e) {
            System.out.println("refused: " + e.getMessage());
        }
        try {
            System.out.println("desktop: " + Dirs.desktop());
        } catch (IllegalStateException e) {
            System.out.println("refused: " + e.getMessage());
        }
        System.out.println("temp: " + Dirs.temp());

        System.out.println("an empty clipboard: [" + Clipboard.text().toCompletableFuture().get() + "]");
        Clipboard.setText("héllo from LazyVM").toCompletableFuture().get();
        System.out.println("pasted: " + Clipboard.text().toCompletableFuture().get());
        StringBuilder big = new StringBuilder();
        for (int i = 0; i <= Clipboard.MAX_BYTES; i++) big.append('x');
        try {
            Clipboard.setText(big.toString()).toCompletableFuture().get();
            System.out.println("a large copy was taken");
        } catch (ExecutionException e) {
            MessengerException m = (MessengerException) e.getCause();
            System.out.println("a large copy: EMSGSIZE " + (m.errno() == MessengerException.EMSGSIZE));
        }
        System.out.println("still pasted: " + Clipboard.text().toCompletableFuture().get());

        String note = Dirs.temp() + "/lazyos-note.txt";
        try (OutputStream out = new FileOutputStream(note)) {
            out.write("a note\n".getBytes(StandardCharsets.UTF_8));
        }
        System.out.println("type: " + Open.typeOf(note).toCompletableFuture().get());
        System.out.println("opened: " + Open.file(note).toCompletableFuture().get());

        Trace.pass("LAZYOS:SERVICES");
        System.out.println("traced");
    }
}
