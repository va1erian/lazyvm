//! The reactor's waker: how a Java thread makes the parked reactor look at its
//! requests.
//!
//! On Unix it is a socket pair whose reading end is registered in the poll: a
//! wake writes a byte, and the reactor reads them all back ([`Wake::drain`])
//! once it is awake. `mio`'s own `Waker` is an eventfd it never reads, which
//! works only where epoll honours edge triggering; LazyOS's epoll is level
//! triggered, so that eventfd stayed readable after the first wake and the
//! reactor never parked again (an idle Messenger app took a whole core). On
//! Windows `mio`'s `Waker` posts a completion, which needs no draining.

use std::io;

use mio::{Registry, Token};

pub(crate) struct Wake {
    #[cfg(unix)]
    writer: mio::net::UnixStream,
    #[cfg(unix)]
    reader: mio::net::UnixStream,
    #[cfg(not(unix))]
    waker: mio::Waker,
}

impl Wake {
    #[cfg(unix)]
    pub(crate) fn new(registry: &Registry, token: Token) -> io::Result<Wake> {
        let (writer, mut reader) = mio::net::UnixStream::pair()?;
        registry.register(&mut reader, token, mio::Interest::READABLE)?;
        Ok(Wake { writer, reader })
    }

    #[cfg(not(unix))]
    pub(crate) fn new(registry: &Registry, token: Token) -> io::Result<Wake> {
        Ok(Wake {
            waker: mio::Waker::new(registry, token)?,
        })
    }

    /// Makes the reactor's current or next park return.
    #[cfg(unix)]
    pub(crate) fn wake(&self) -> io::Result<()> {
        use std::io::Write;
        loop {
            match (&self.writer).write(&[1]) {
                Ok(_) => return Ok(()),
                // Full: the reactor has bytes to read, so it is woken already.
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
    }

    #[cfg(not(unix))]
    pub(crate) fn wake(&self) -> io::Result<()> {
        self.waker.wake()
    }

    /// Takes back every wake so far, so the next park waits for a new one.
    /// The reactor calls it before it looks at the requests, so a wake that
    /// comes later is still there for the next park.
    #[cfg(unix)]
    pub(crate) fn drain(&self) {
        use std::io::Read;
        let mut bytes = [0u8; 64];
        loop {
            match (&self.reader).read(&mut bytes) {
                Ok(n) if n > 0 => continue,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                // Empty (WouldBlock), or closed or failed: nothing more to take.
                _ => return,
            }
        }
    }

    #[cfg(not(unix))]
    pub(crate) fn drain(&self) {}
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::Duration;

    use mio::{Events, Poll, Token};

    use super::Wake;

    /// Whether `poll` reports `token` within `ms`.
    fn woken(poll: &mut Poll, events: &mut Events, token: Token, ms: u64) -> bool {
        poll.poll(events, Some(Duration::from_millis(ms)))
            .unwrap_or_else(|e| panic!("poll: {e}"));
        events.iter().any(|e| e.token() == token)
    }

    #[test]
    fn a_drained_wake_lets_the_next_park_wait() {
        let token = Token(7);
        let mut poll = Poll::new().unwrap_or_else(|e| panic!("{e}"));
        let mut events = Events::with_capacity(8);
        let wake = Wake::new(poll.registry(), token).unwrap_or_else(|e| panic!("{e}"));
        for _ in 0..3 {
            wake.wake().unwrap_or_else(|e| panic!("wake: {e}"));
        }
        assert!(
            woken(&mut poll, &mut events, token, 1000),
            "a wake ends the park"
        );
        wake.drain();
        assert!(
            !woken(&mut poll, &mut events, token, 50),
            "drained: the park waits"
        );
        wake.wake().unwrap_or_else(|e| panic!("wake: {e}"));
        assert!(
            woken(&mut poll, &mut events, token, 1000),
            "a later wake still counts"
        );
    }
}
