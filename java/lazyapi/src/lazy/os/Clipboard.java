package lazy.os;

import java.nio.charset.StandardCharsets;
import java.util.Collections;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import lazy.msg.MessengerException;
import os.lazy.clipboard.v1.Payload;

/**
 * Text on LazyOS's clipboard, shared with every app of the session (docs/os.md, "Clipboard"),
 * through the generated client of {@code os.lazy.clipboard.v1}. Text travels inside the message,
 * up to {@link #MAX_BYTES} bytes of UTF-8; larger text is refused with {@code EMSGSIZE} both ways,
 * never cut or read as empty.
 */
public final class Clipboard {
    /** The most text, in UTF-8 bytes, a copy or a paste moves: the service's inline cap. */
    public static final int MAX_BYTES = 8 * 1024;

    private static final String TEXT = "text/plain";
    private static final String OWNER = "lazyvm";

    private Clipboard() {}

    /** Copies {@code text}; the stage completes when the clipboard holds it. */
    public static CompletionStage<Void> setText(String text) {
        byte[] bytes = text.getBytes(StandardCharsets.UTF_8);
        if (bytes.length > MAX_BYTES) {
            return failed(tooLarge(bytes.length));
        }
        Payload payload = new Payload().mime(TEXT).bytes(bytes);
        return client().offer(OWNER, null, Collections.singletonList(TEXT),
                Collections.singletonList(payload)).thenApply(token -> null);
    }

    /**
     * The newest text on the clipboard, or {@code ""} when it holds none. Fails with
     * {@code EMSGSIZE} when the text is larger than {@link #MAX_BYTES}.
     */
    public static CompletionStage<String> text() {
        os.lazy.clipboard.v1.Clipboard clipboard = client();
        // The service answers ENOENT both for an empty clipboard and for one without text, and
        // a name nobody serves is ENOENT too: asking what it holds first keeps an absent
        // service an error.
        return clipboard.current().thenCompose(offer -> {
            if (offer == null || !offer.mimes.contains(TEXT)) {
                return CompletableFuture.completedFuture("");
            }
            return clipboard.request(offer.token, TEXT).thenCompose(reply -> {
                if (reply.size > reply.bytes.length) {
                    return failed(tooLarge(reply.size));
                }
                return CompletableFuture.completedFuture(new String(reply.bytes, StandardCharsets.UTF_8));
            });
        });
    }

    private static os.lazy.clipboard.v1.Clipboard client() {
        return os.lazy.clipboard.v1.Clipboard.connect();
    }

    private static MessengerException tooLarge(long bytes) {
        return MessengerException.of(MessengerException.EMSGSIZE,
                "clipboard text of " + bytes + " bytes; lazy.os moves at most " + MAX_BYTES);
    }

    private static <T> CompletionStage<T> failed(Throwable t) {
        CompletableFuture<T> f = new CompletableFuture<>();
        f.completeExceptionally(t);
        return f;
    }
}
