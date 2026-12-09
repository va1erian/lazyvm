// NEEDS: msg
package lazy.msg;

import app.test.demo.v1.Demo;
import app.test.demo.v1.DemoError;
import app.test.demo.v1.DemoException;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.TimeUnit;
import lazy.async.Loop;

/**
 * What a failing service sends (docs/msg.md section 5, "Faults"), beyond Errors: the detail of
 * the standard error (domain, hint, docs), a declared error raised after an await, a method that
 * returns no stage, a oneway that fails (reported where it ran, the caller is not told), and a
 * service that goes on answering after all of them.
 */
public class Faults {
    static final class Failing extends Store {
        @Override
        public CompletionStage<String> get(String key) {
            switch (key) {
                case "detail":
                    return failed(new MessengerException("", 1, "quota spent", "os.lazy.quota", "free some space",
                            "err.quota.spent"));
                case "later":
                    return Loop.delay(5, TimeUnit.MILLISECONDS).thenCompose(v -> failed(new DemoException(DemoError.BUSY)));
                case "nostage":
                    return null;
                default:
                    return super.get(key);
            }
        }

        @Override
        public CompletionStage<Void> poke(String text) {
            if (text.equals("fail")) throw new IllegalStateException("poke refused");
            return super.poke(text);
        }
    }

    static void show(String what, CompletionStage<?> call) throws InterruptedException {
        try {
            System.out.println(what + ": " + call.toCompletableFuture().get());
        } catch (ExecutionException e) {
            MessengerException m = (MessengerException) e.getCause();
            System.out.println(what + ": " + m.getClass().getSimpleName() + " " + m.getMessage() + " code=" + m.code()
                    + " errno=" + m.errno() + " domain=" + m.domain() + " hint=" + m.hint() + " docs=" + m.docs());
        }
    }

    public static void main(String[] args) throws Exception {
        CompletableFuture<Throwable> reported = new CompletableFuture<>();
        Thread.setDefaultUncaughtExceptionHandler((t, e) -> reported.complete(e));
        Registration reg = Demo.serve(new Failing());
        Demo demo = Demo.connect();
        show("detail", demo.get("detail"));
        show("later", demo.get("later"));
        show("nostage", demo.get("nostage"));
        show("failing oneway", demo.poke("fail"));
        System.out.println("reported by the service: " + reported.get().getMessage());
        demo.put("k", "v").toCompletableFuture().get();
        show("afterwards", demo.get("k"));
        reg.close();
    }
}
