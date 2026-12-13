// VMARGS: -Dlazy.ui=headless
// NEEDS: msg
package lazy.msg;

import app.test.demo.v1.Demo;
import java.util.concurrent.ExecutionException;
import lazy.internal.ui.Headless;
import lazy.ui.Ui;
import lazy.ui.Window;

/**
 * A name served from the UI thread answers there, and Ui.run's return withdraws it: the program
 * ends although it never closed the registration, and a later call finds nobody.
 */
public class UiServe {
    public static void main(String[] args) throws Exception {
        Headless.font(lazy.ui.Home.class, "DroidSans.ttf");
        final Thread ui = Thread.currentThread();
        final String[] where = new String[1];
        Window w = Ui.window("UiServe", 320, 120).content(Ui.column().padding(8).add(Ui.label("serving")));
        Headless.run(w, () -> {
            Demo.publish("app.test.uiserve", new Store() {
                @Override
                public java.util.concurrent.CompletionStage<Long> whoami() {
                    where[0] = Thread.currentThread() == ui ? "the UI thread" : "another thread";
                    return super.whoami();
                }
            });
            java.util.concurrent.CompletableFuture<Long> uid = Demo.connect("app.test.uiserve").whoami().toCompletableFuture();
            // The request is queued for this thread, which is busy until now.
            while (!uid.isDone()) Headless.drain();
            System.out.println("answered on " + where[0]);
        });
        try {
            Demo.connect("app.test.uiserve").whoami().toCompletableFuture().get();
            System.out.println("still served after Ui.run");
        } catch (ExecutionException e) {
            System.out.println("after Ui.run: " + e.getCause().getMessage());
        }
    }
}
