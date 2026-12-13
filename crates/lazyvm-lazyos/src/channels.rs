// SPDX-License-Identifier: GPL-3.0-or-later
//! Channel objects (MIDL's `Channel<I>`, docs/msg.md section 5) on LazyOS.
//! A listener a call carries is a pair this process makes: it keeps one end
//! and the call moves the other to the service, which sends its events on it
//! (LazyOS `docs/midl.md`, "Objects"). An end a request brought is the
//! service's side: events go out on it, and its hang-up tells the service the
//! client went away.
//!
//! The reactor parks on an end only while Java listens to it, beside the
//! served names and the subscriptions, so the eight endpoints one `wait`
//! names are shared by all three ([`crate::messenger::Kernel::slots`]).

use std::collections::HashMap;

use lazyos_sys::msg::{self, parcel};
use libmessenger::errno::{EAGAIN, EBUSY, EINTR, EMSGSIZE, ENOENT, ENOSPC, EPIPE, ETIMEDOUT};
use libmessenger::{Object, Parcel, flags};
use platform::messenger::{Answer, ChannelEvent};

use crate::messenger::errno;

/// One end this process holds.
struct End {
    /// The other end of a pair, until a call moves it; `None` for an end a
    /// request brought, or once it moved.
    unsent: Option<u64>,
    /// Whether it is a kept end, whose messages are events for Java; a
    /// received end's are dropped.
    events: bool,
    /// The listen waiting on it.
    listen: Option<u64>,
}

#[derive(Default)]
pub struct Channels {
    ends: HashMap<u64, End>,
}

fn failed(code: i64, delivered: bool) -> Answer {
    Answer::Failed {
        errno: errno(code),
        delivered,
    }
}

impl Channels {
    /// Makes a pair and keeps one end, or refuses when `free` wait slots
    /// are gone: a kept end is always listened to.
    pub fn pair(&mut self, free: usize) -> Result<u64, i32> {
        if free == 0 {
            return Err(errno(-ENOSPC));
        }
        let (kept, sent) = msg::create_pair().map_err(errno)?;
        let end = End {
            unsent: Some(sent),
            events: true,
            listen: None,
        };
        self.ends.insert(kept, end);
        Ok(kept)
    }

    /// Takes over an end a request brought, for Java to claim.
    pub fn adopt(&mut self, handle: u64) {
        let end = End {
            unsent: None,
            events: false,
            listen: None,
        };
        self.ends.insert(handle, end);
    }

    /// The wait slots taken: kept ends, and received ends being listened to.
    pub fn slots(&self) -> usize {
        self.ends
            .values()
            .filter(|e| e.events || e.listen.is_some())
            .count()
    }

    /// The parcel objects for `channels`: the unsent end of a pair, or a
    /// received end itself. An unknown handle is `ENOENT`, and nothing moves.
    pub fn objects(&self, channels: &[u64]) -> Result<Vec<Object>, i64> {
        channels
            .iter()
            .map(|handle| match self.ends.get(handle) {
                Some(End {
                    unsent: Some(sent), ..
                }) => Ok(Object::Channel(*sent)),
                Some(End { events: false, .. }) => Ok(Object::Channel(*handle)),
                _ => Err(-ENOENT),
            })
            .collect()
    }

    /// The call naming `channels` was queued, so their ends moved: a pair
    /// keeps its own end, a received end is gone (its listen fails).
    pub fn moved(&mut self, channels: &[u64], done: &mut Vec<(u64, Answer)>) {
        for handle in channels {
            let Some(end) = self.ends.get_mut(handle) else {
                continue;
            };
            if end.events {
                end.unsent = None;
            } else if let Some(end) = self.ends.remove(handle)
                && let Some(id) = end.listen
            {
                done.push((id, failed(-EPIPE, true)));
            }
        }
    }

    /// Waits on `channel` under `id`, if a slot is `free` for a received end.
    /// One listen at a time: a second is refused rather than leave the first
    /// unanswered.
    pub fn listen(&mut self, id: u64, channel: u64, free: usize, done: &mut Vec<(u64, Answer)>) {
        match self.ends.get_mut(&channel) {
            Some(end) if end.listen.is_some() => done.push((id, failed(-EBUSY, false))),
            Some(end) if end.events || free > 0 => end.listen = Some(id),
            Some(_) => done.push((id, failed(-ENOSPC, false))),
            None => done.push((id, failed(-EPIPE, false))),
        }
    }

    pub fn cancel(&mut self, id: u64) {
        for end in self.ends.values_mut().filter(|e| e.listen == Some(id)) {
            end.listen = None;
        }
    }

    /// Sends one event on a received end.
    pub fn emit(&mut self, channel: u64, interface: u64, method: u32, body: Vec<u8>) -> Answer {
        if !matches!(self.ends.get(&channel), Some(End { events: false, .. })) {
            return failed(-EPIPE, false);
        }
        let event = parcel::request(interface, method, flags::ONE_WAY, body);
        match parcel::send(channel, &event) {
            Ok(()) => Answer::Reply(Vec::new()),
            Err(code) => failed(code, false),
        }
    }

    /// Closes `channel` and the unsent end of its pair; its listen fails.
    pub fn close(&mut self, channel: u64, done: &mut Vec<(u64, Answer)>) {
        let Some(end) = self.ends.remove(&channel) else {
            return;
        };
        if let Some(sent) = end.unsent {
            let _ = msg::close(sent);
        }
        // Either way the peer sees this side go: a kept end is ours alone,
        // and a received end is released as LazyOS's `Message` does, in case
        // another holder shares its side.
        let _ = if end.events {
            msg::close(channel)
        } else {
            msg::release(channel)
        };
        if let Some(id) = end.listen {
            done.push((id, failed(-EPIPE, false)));
        }
    }

    /// The ends to park on: those with a listen waiting.
    pub fn waiting(&self) -> Vec<u64> {
        let waiting = self.ends.iter().filter(|(_, e)| e.listen.is_some());
        waiting.map(|(&handle, _)| handle).collect()
    }

    /// Reads what woke each of `endpoints`: an event for a kept end's
    /// listen, a message a received end drops, or the hang-up that fails
    /// the listen. A transient failure waits for the next message.
    pub fn take(&mut self, endpoints: &[u64], buf: &mut [u8], done: &mut Vec<(u64, Answer)>) {
        for &handle in endpoints {
            let Some(end) = self.ends.get(&handle) else {
                continue;
            };
            let (Some(id), events) = (end.listen, end.events) else {
                continue;
            };
            let answer = match msg::recv_from(handle, buf, msg::EXPIRED_DEADLINE) {
                Err(code) if [ETIMEDOUT, EMSGSIZE, EAGAIN, EINTR].contains(&-code) => continue,
                Err(_) => failed(-EPIPE, true),
                Ok((result, _)) => {
                    let parcel = Parcel::decode(&buf[..result.bytes as usize]);
                    // Events carry no objects here; whatever came is let go.
                    for &object in result.delivered() {
                        let _ = msg::release(object);
                    }
                    if result.value != 0 {
                        let _ =
                            parcel::reply(result.value, &libmessenger::server::bad_request(0, 0));
                    }
                    match parcel {
                        Ok(p) if events && result.value == 0 => Answer::Reply(
                            ChannelEvent {
                                interface: p.header.interface_id,
                                method: p.header.method,
                                body: p.body,
                            }
                            .encode(),
                        ),
                        _ => continue,
                    }
                }
            };
            if let Some(end) = self.ends.get_mut(&handle) {
                end.listen = None;
            }
            done.push((id, answer));
        }
    }
}
