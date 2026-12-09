// NEEDS: msg
package lazy.msg;

import app.test.demo.v1.Demo;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.concurrent.ExecutionException;
import lazy.async.Loop;

/**
 * Replies that come later (docs/msg.md section 5): a method's stage completed after the method
 * returned is the reply, the service goes on answering other calls meanwhile, a held reply whose
 * caller gave up is dropped, and a name withdrawn while it holds a call fails that call.
 */
public class LateReply {
    /** A store whose {@code get} of a key not there yet waits for the {@code put} that brings it. */
    static final class Held extends Store {
        private final List<String> keys = new ArrayList<>();
        private final List<CompletableFuture<String>> waiting = new ArrayList<>();

        @Override
        public CompletionStage<String> get(String key) {
            if (!key.startsWith("later")) return super.get(key);
            CompletableFuture<String> reply = new CompletableFuture<>();
            keys.add(key);
            waiting.add(reply);
            System.out.println("service: holding get " + key);
            return reply;
        }

        @Override
        public CompletionStage<Void> put(String key, String value) {
            int i = keys.indexOf(key);
            if (i >= 0) {
                keys.remove(i);
                System.out.println("service: answering the held get " + key);
                waiting.remove(i).complete(value);
            }
            return super.put(key, value);
        }

        /** {@code wait(0)} is held for ever; Wait has no retry, so withdrawing the name ends it. */
        @Override
        public CompletionStage<Long> wait_(long millis) {
            if (millis == 0) return new CompletableFuture<>();
            return super.wait_(millis);
        }
    }

    public static void main(String[] args) throws Exception {
        Registration reg = Demo.serve(new Held());
        Demo demo = Demo.connect();
        CompletableFuture<String> held = demo.get("later").toCompletableFuture();
        // The service is free while it holds a reply: this call is answered first.
        demo.put("x", "1").toCompletableFuture().get();
        System.out.println("put x answered; the get is still held: " + !held.isDone());
        demo.put("later", "at last").toCompletableFuture().get();
        System.out.println("held get: " + held.get());

        // A caller that gives up: the service's later answer reaches nobody and breaks nothing.
        CompletableFuture<String> abandoned = demo.get("later2").toCompletableFuture();
        demo.put("x", "2").toCompletableFuture().get();
        abandoned.cancel(false);
        demo.put("later2", "too late").toCompletableFuture().get();
        System.out.println("after the abandoned get: " + demo.get("x").toCompletableFuture().get());

        // Withdrawing the name fails the call it holds.
        CompletableFuture<Long> orphan = demo.wait_(0).toCompletableFuture();
        demo.put("x", "3").toCompletableFuture().get();
        CompletableFuture<Void> closed = new CompletableFuture<>();
        Loop.executor().execute(() -> {
            reg.close();
            closed.complete(null);
        });
        closed.get();
        try {
            System.out.println("held through close: " + orphan.get());
        } catch (ExecutionException e) {
            MessengerException m = (MessengerException) e.getCause();
            System.out.println("held through close: " + m.getMessage() + " errno=" + m.errno());
        }
    }
}
