package lazy.msg;

import lazy.internal.msg.Calls;

/**
 * Who sent the call a service is answering: the credential the kernel stamped on it (docs/msg.md
 * section 5). It is read with {@link #current} rather than passed to every method, so the methods
 * that do not authorize stay short.
 */
public interface Caller {
    /**
     * The caller of the call being dispatched on this thread, or null. It is set while a service
     * method runs up to its first {@code await}, so a method that checks it reads it first.
     */
    static Caller current() {
        return Calls.current();
    }

    long uid();

    long gid();

    /** The capability bits. */
    long caps();

    /** The app label id; 0 for a platform task. */
    long label();

    /** The login session; 0 for none. */
    long session();

    /** The sending task's slot, for keying a per-client table only. */
    long sender();
}
