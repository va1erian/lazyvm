// NEEDS: msg
package lazy.msg;

import app.test.demo.v1.Demo;
import app.test.demo.v1.DemoException;
import java.util.concurrent.ExecutionException;

/**
 * Nothing in lazy.msg is Java-only or Siesta-only (docs/msg.md section 9): a Java client calls a
 * service written in Siesta (ServeEchoSiesta.sie), and a Siesta client calls the Java Store, with
 * a declared error each way and the caller's credential in the Siesta service. Listeners across
 * languages are MsgDemo's and Events' (loopback): LazyOS lets only interfaces its own IDL declares
 * carry a channel (docs/msg.md section 5).
 */
public class ServeEcho {
    public static void main(String[] args) throws Exception {
        Registration java = Demo.serve("app.test.java", new Store());
        Registration siesta = Demo.serve("app.test.siesta", new SiestaNotes());

        Demo notes = Demo.connect("app.test.siesta");
        notes.put("lang", "java wrote this").toCompletableFuture().get();
        System.out.println("java -> siesta get: " + notes.get("lang").toCompletableFuture().get());
        System.out.println("java -> siesta whoami: " + notes.whoami().toCompletableFuture().get());
        try {
            notes.get("missing").toCompletableFuture().get();
        } catch (ExecutionException e) {
            DemoException d = (DemoException) e.getCause();
            System.out.println("java -> siesta missing: " + d.error() + " " + d.getMessage());
        }

        for (String line : new SiestaClient().run("app.test.java").toCompletableFuture().get().split("\n")) {
            System.out.println("siesta -> java " + line);
        }
        siesta.close();
        java.close();
    }
}
