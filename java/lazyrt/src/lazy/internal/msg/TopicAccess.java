package lazy.internal.msg;

import lazy.msg.Qos;
import lazy.msg.Topic;
import lazy.msg.TopicFilter;

/**
 * How generated topic accessors make a {@link Topic} or {@link TopicFilter}: their constructors take
 * a codec, a runtime type, so they are package-private, and {@code lazy.msg.TopicFilter} lends them
 * here when it is initialized (the shape of {@code lazy.internal.ui.UiAccess}).
 */
public final class TopicAccess {
    /** The constructors {@code lazy.msg} lends. */
    public interface Ops {
        <T> Topic<T> topic(String name, Qos qos, boolean retained, Topics.Codec<T> codec);

        <T> TopicFilter<T> filter(String filter, Qos qos, Topics.Codec<T> codec);
    }

    private static Ops ops;

    private TopicAccess() {}

    public static void set(Ops o) {
        if (ops != null) throw new IllegalStateException("already set");
        ops = o;
    }

    /** The concrete topic {@code name}. */
    public static <T> Topic<T> topic(String name, Qos qos, boolean retained, Topics.Codec<T> codec) {
        return ops().topic(name, qos, retained, codec);
    }

    /** The topics {@code filter} matches. */
    public static <T> TopicFilter<T> filter(String filter, Qos qos, Topics.Codec<T> codec) {
        return ops().filter(filter, qos, codec);
    }

    private static Ops ops() {
        if (ops == null) {
            try {
                // Initializing the class runs the static block that lends the constructors.
                Class.forName("lazy.msg.TopicFilter", true, TopicAccess.class.getClassLoader());
            } catch (ClassNotFoundException e) {
                throw new IllegalStateException(e);
            }
        }
        return ops;
    }
}
