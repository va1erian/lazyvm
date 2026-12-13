// NEEDS: lazyos-msg
// BESIDE: serve
package lazy.msg;

import app.test.demo.v1.Demo;
import app.test.demo.v1.SumArgs;
import java.util.concurrent.CompletionStage;
import java.util.concurrent.ExecutionException;

/**
 * Two processes inside LazyOS (plan-2 S10-03): `lazyos_test.py --msg` starts this class with
 * `serve` in the background (its output is judged against TwoProcesses.beside.out), and then
 * runs it as the client, which calls the `app.test.echo` the other process serves and asks it to
 * stop. The client retries its first call while the name is not registered yet: LazyOS resolves
 * a name at once, and the server's VM may still be starting.
 */
public class TwoProcesses {
    static final String NAME = "app.test.echo";
    /** How long the client waits for the server to register, in 100 ms steps. */
    static final int TRIES = 600;

    public static void main(String[] args) throws Exception {
        if (args.length > 0 && args[0].equals("serve")) {
            serve();
        } else {
            call();
        }
    }

    static void serve() {
        Server server = new Server();
        server.published = Demo.publish(NAME, server);
        System.out.println("serving " + server.published.name());
    }

    /** The Store, stopping its service when poked with "bye"; the program ends with it. */
    static final class Server extends Store {
        Published published;
        long caller = -1;

        @Override
        public CompletionStage<Long> whoami() {
            CompletionStage<Long> uid = super.whoami();
            caller = uid.toCompletableFuture().join();
            return uid;
        }

        @Override
        public CompletionStage<Void> poke(String text) {
            CompletionStage<Void> done = super.poke(text);
            if (text.equals("bye")) {
                System.out.println("server: the caller was uid " + caller);
                published.stop();
                System.out.println("server: stopped");
            }
            return done;
        }
    }

    static void call() throws Exception {
        Demo echo = Demo.connect(NAME);
        long uid = first(echo);
        System.out.println("client: reached " + NAME + " in another process, as uid " + uid);
        echo.put("from", "the client").toCompletableFuture().get();
        System.out.println("client: get from = " + echo.get("from").toCompletableFuture().get());
        System.out.println("client: 1+2+3+4 = " + echo.sum(new SumArgs().a(1).b(2).c(3).d(4)).toCompletableFuture().get());
        echo.poke("bye").toCompletableFuture().get();
        System.out.println("client: done");
    }

    /** The first call, retried while the name is not there yet. */
    static long first(Demo echo) throws Exception {
        for (int i = 1; ; i++) {
            try {
                return echo.whoami().toCompletableFuture().get();
            } catch (ExecutionException e) {
                boolean absent = e.getCause() instanceof MessengerException
                        && ((MessengerException) e.getCause()).errno() == MessengerException.ENOENT;
                if (!absent || i == TRIES) throw e;
                Thread.sleep(100);
            }
        }
    }
}
