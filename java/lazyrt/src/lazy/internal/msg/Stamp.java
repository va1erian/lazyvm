package lazy.internal.msg;

import lazy.msg.Caller;

/** A {@link Caller} as a transport read it off a request. */
final class Stamp implements Caller {
    private final long uid, gid, caps, label, session, sender;

    Stamp(long uid, long gid, long caps, long label, long session, long sender) {
        this.uid = uid;
        this.gid = gid;
        this.caps = caps;
        this.label = label;
        this.session = session;
        this.sender = sender;
    }

    @Override
    public long uid() {
        return uid;
    }

    @Override
    public long gid() {
        return gid;
    }

    @Override
    public long caps() {
        return caps;
    }

    @Override
    public long label() {
        return label;
    }

    @Override
    public long session() {
        return session;
    }

    @Override
    public long sender() {
        return sender;
    }

    @Override
    public String toString() {
        return "Caller[uid=" + uid + ", gid=" + gid + ", label=" + label + ", session=" + session + "]";
    }
}
