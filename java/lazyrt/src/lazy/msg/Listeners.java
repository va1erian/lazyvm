package lazy.msg;

import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import java.util.function.Consumer;

/**
 * The listeners a service sends events to (docs/msg.md section 5): add each one a client hands
 * a call, and it leaves the set by itself when its client stops listening or goes away. A service
 * stops one with its {@code stopListening()}, or all with {@link #stopAll}.
 *
 * <p>A service runs on one home, one call at a time, so the set is meant for that thread; it is
 * still safe to read from another.
 */
public final class Listeners<L> {
    private final Set<L> members = new LinkedHashSet<>();
    private Consumer<L> left;

    /**
     * Adds {@code listener}, a listener a call brought; it is removed when its channel closes,
     * from either side. Adding it twice keeps one.
     */
    public void add(L listener) {
        if (listener == null) throw new NullPointerException("listener");
        synchronized (members) {
            if (!members.add(listener)) return;
        }
        lazy.internal.msg.Channels.link(listener).closed().thenRun(() -> leave(listener));
    }

    /** Runs {@code action} for each listener, in the order they came; it may stop some. */
    public void each(Consumer<L> action) {
        for (L l : snapshot()) action.accept(l);
    }

    /** Runs {@code action} with each listener as it leaves, whichever side closed its channel. */
    public void onLeave(Consumer<L> action) {
        synchronized (members) {
            left = action;
        }
    }

    /** Stops every listener: each client sees its channel close. */
    public void stopAll() {
        for (L l : snapshot()) lazy.internal.msg.Channels.link(l).close();
    }

    public int size() {
        synchronized (members) {
            return members.size();
        }
    }

    public boolean isEmpty() {
        return size() == 0;
    }

    private List<L> snapshot() {
        synchronized (members) {
            return new ArrayList<>(members);
        }
    }

    private void leave(L listener) {
        Consumer<L> action;
        synchronized (members) {
            if (!members.remove(listener)) return;
            action = left;
        }
        if (action != null) action.accept(listener);
    }
}
