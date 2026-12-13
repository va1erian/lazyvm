package lazy.os;

import java.util.concurrent.CompletionStage;
import os.lazy.mimed.v1.Mimed;

/**
 * Opening a file with the app LazyOS associates with its type (docs/os.md, "Open"), through the
 * generated client of {@code os.lazy.mimed.v1}: {@code await Open.file("/home/user/a.txt")}.
 */
public final class Open {
    private static final String VERB = "open";

    private Open() {}

    /** Opens {@code path} with its type's app; the stage tells which app, and whether it started. */
    public static CompletionStage<Opened> file(String path) {
        return Mimed.connect().open(path, VERB)
                .thenApply(reply -> new Opened(reply.app, reply.mime, reply.launched));
    }

    /** The MIME type LazyOS gives {@code path}, from its name and contents. */
    public static CompletionStage<String> typeOf(String path) {
        return Mimed.connect().guess(path);
    }
}
