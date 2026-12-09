//! The natives of `lazy.internal.Reactor` (docs/async.md). The reactor itself
//! is `platform::reactor`, its sockets `platform::net`; these check arguments
//! and move values.

use platform::messenger::{self, Call, Request};
use platform::net;
use platform::reactor::{self, Completion, Outcome};
use vm::heap::Array;
use vm::{Ref, Value, Vm, VmError, VmResult};

use crate::{arg, int, long, obj, ret_int, ret_void};

const REACTOR: &str = "lazy/internal/Reactor";

fn id(args: &[Value], i: usize) -> VmResult<u64> {
    Ok(long(args, i)? as u64)
}

fn io_failure(e: std::io::Error) -> VmError {
    VmError::exception("java/io/IOException", e.to_string())
}

fn port(args: &[Value], i: usize) -> VmResult<u16> {
    u16::try_from(int(args, i)?)
        .map_err(|_| VmError::exception("java/lang/IllegalArgumentException", "port"))
}

pub fn register(vm: &mut Vm) {
    vm.register_native(REACTOR, "timer0", "(JJ)V", |_, a| {
        let nanos = u64::try_from(long(a, 1)?)
            .map_err(|_| VmError::exception("java/lang/IllegalArgumentException", "negative"))?;
        reactor::timer(id(a, 0)?, nanos).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(REACTOR, "cancel0", "(J)V", |_, a| {
        reactor::cancel(id(a, 0)?);
        ret_void()
    });
    vm.register_native(REACTOR, "take0", "([J[J[Ljava/lang/Object;)I", take0);
    vm.register_native(REACTOR, "wake0", "()V", |_, _| {
        reactor::wake_taker();
        ret_void()
    });
    vm.register_native(REACTOR, "wakes0", "()J", |_, _| {
        Ok(Some(Value::Long(reactor::wakes() as i64)))
    });
    vm.register_native(REACTOR, "connect0", "(JLjava/lang/String;I)V", |vm, a| {
        let host = vm.string_arg(arg(a, 1)?)?;
        net::connect(id(a, 0)?, host, port(a, 2)?).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(REACTOR, "listen0", "(JLjava/lang/String;I)V", |vm, a| {
        let host = vm.string_arg(arg(a, 1)?)?;
        net::listen(id(a, 0)?, host, port(a, 2)?).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(REACTOR, "accept0", "(JJ)V", |_, a| {
        net::accept(id(a, 0)?, id(a, 1)?).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(REACTOR, "read0", "(JJZ)V", |_, a| {
        net::read(id(a, 0)?, id(a, 1)?, int(a, 2)? != 0).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(REACTOR, "write0", "(JJ[B)V", write0);
    vm.register_native(
        REACTOR,
        "msgCall0",
        "(JLjava/lang/String;JI[BZJ[J)V",
        msg_call0,
    );
    vm.register_native(REACTOR, "msgPair0", "()J", |vm, _| {
        let made = vm.blocking(messenger::pair);
        Ok(Some(Value::Long(handle_or_errno(
            made.map_err(io_failure)?,
        ))))
    });
    vm.register_native(REACTOR, "msgListen0", "(JJ)V", |_, a| {
        let r = Request::Listen {
            id: id(a, 0)?,
            channel: id(a, 1)?,
        };
        messenger::request(r).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(REACTOR, "msgEmit0", "(JJJI[B)V", |vm, a| {
        let r = Request::Emit {
            id: id(a, 0)?,
            channel: id(a, 1)?,
            interface: long(a, 2)? as u64,
            method: int(a, 3)? as u32,
            body: bytes_arg(vm, a, 4)?,
        };
        messenger::request(r).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(REACTOR, "msgClose0", "(J)V", |_, a| {
        messenger::request(Request::Close { channel: id(a, 0)? }).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(
        REACTOR,
        "msgServe0",
        "(Ljava/lang/String;JLjava/lang/String;)J",
        msg_serve0,
    );
    vm.register_native(REACTOR, "msgReceive0", "(JJ)V", |_, a| {
        let r = Request::Receive {
            id: id(a, 0)?,
            served: id(a, 1)?,
        };
        messenger::request(r).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(REACTOR, "msgReply0", "(J[B)V", |vm, a| {
        let body = bytes_arg(vm, a, 1)?;
        messenger::request(Request::Reply {
            txn: id(a, 0)?,
            body,
        })
        .map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(REACTOR, "msgUnserve0", "(J)V", |_, a| {
        messenger::request(Request::Unserve { served: id(a, 0)? }).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(
        REACTOR,
        "msgSubscribe0",
        "(Ljava/lang/String;)J",
        msg_subscribe0,
    );
    vm.register_native(REACTOR, "msgNext0", "(JJ)V", |_, a| {
        let r = Request::Next {
            id: id(a, 0)?,
            subscription: id(a, 1)?,
        };
        messenger::request(r).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(REACTOR, "msgUnsubscribe0", "(J)V", |_, a| {
        let r = Request::Unsubscribe {
            subscription: id(a, 0)?,
        };
        messenger::request(r).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(
        REACTOR,
        "msgPublish0",
        "(JLjava/lang/String;[BZ)V",
        |vm, a| {
            let r = Request::Publish {
                id: id(a, 0)?,
                topic: vm.string_arg(arg(a, 1)?)?,
                payload: bytes_arg(vm, a, 2)?,
                retained: int(a, 3)? != 0,
            };
            messenger::request(r).map_err(io_failure)?;
            ret_void()
        },
    );
    vm.register_native(REACTOR, "msgAvailable0", "()Z", |_, _| {
        Ok(Some(Value::Int(i32::from(messenger::available()))))
    });
    vm.register_native(REACTOR, "close0", "(JJ)V", |_, a| {
        net::close(id(a, 0)?, id(a, 1)?).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(REACTOR, "closeListener0", "(JJ)V", |_, a| {
        net::close_listener(id(a, 0)?, id(a, 1)?).map_err(io_failure)?;
        ret_void()
    });
    vm.register_native(REACTOR, "abort0", "(J)V", |_, a| {
        // A failed wake leaves it queued for the reactor's next turn.
        let _ = net::abort(id(a, 0)?);
        ret_void()
    });
}

fn write0(vm: &mut Vm, args: &[Value]) -> VmResult<Option<Value>> {
    let bytes = bytes_arg(vm, args, 2)?;
    net::write(id(args, 0)?, id(args, 1)?, bytes).map_err(io_failure)?;
    ret_void()
}

/// `(id, service, interface, method, body, oneway, deadlineMillis, channels)`: one Messenger
/// call (`platform::messenger`); its answer comes back as the operation's bytes.
fn msg_call0(vm: &mut Vm, args: &[Value]) -> VmResult<Option<Value>> {
    let call = Call {
        id: id(args, 0)?,
        service: vm.string_arg(arg(args, 1)?)?,
        interface: long(args, 2)? as u64,
        method: int(args, 3)? as u32,
        body: bytes_arg(vm, args, 4)?,
        oneway: int(args, 5)? != 0,
        deadline_ms: u64::try_from(long(args, 6)?).unwrap_or(0),
        objects: longs_arg(vm, args, 7)?,
    };
    messenger::request(Request::Call(call)).map_err(io_failure)?;
    ret_void()
}

/// `(name, interface, interfaceName)`: the registration's handle, or a
/// negative errno. Blocks until the reactor thread has registered it.
fn msg_serve0(vm: &mut Vm, args: &[Value]) -> VmResult<Option<Value>> {
    let name = vm.string_arg(arg(args, 0)?)?;
    let interface = long(args, 1)? as u64;
    let interface_name = vm.string_arg(arg(args, 2)?)?;
    let served = vm.blocking(|| messenger::serve(name, interface, interface_name));
    Ok(Some(Value::Long(handle_or_errno(
        served.map_err(io_failure)?,
    ))))
}

/// `(filter)`: the subscription's handle, or a negative errno. Blocks until
/// the reactor thread has subscribed.
fn msg_subscribe0(vm: &mut Vm, args: &[Value]) -> VmResult<Option<Value>> {
    let filter = vm.string_arg(arg(args, 0)?)?;
    let subscribed = vm.blocking(|| messenger::subscribe(filter));
    Ok(Some(Value::Long(handle_or_errno(
        subscribed.map_err(io_failure)?,
    ))))
}

/// A handle as Java reads it, an errno as its negation.
fn handle_or_errno(answer: Result<u64, i32>) -> i64 {
    match answer {
        Ok(handle) => handle as i64,
        Err(errno) => -i64::from(errno),
    }
}

/// A copy of the `long[]` argument `i`, as unsigned handles.
fn longs_arg(vm: &Vm, args: &[Value], i: usize) -> VmResult<Vec<u64>> {
    let Array::Long(longs) = vm.heap.array(obj(args, i)?)? else {
        return Err(VmError::Internal("a long[] argument was expected".into()));
    };
    Ok(longs.iter().map(|&l| l as u64).collect())
}

/// A copy of the `byte[]` argument `i`, so the caller may reuse its array.
fn bytes_arg(vm: &Vm, args: &[Value], i: usize) -> VmResult<Vec<u8>> {
    let Array::Byte(bytes) = vm.heap.array(obj(args, i)?)? else {
        return Err(VmError::Internal("a byte[] argument was expected".into()));
    };
    Ok(bytes.iter().map(|&b| b as u8).collect())
}

/// `(ids, handles, payloads)`: a payload is a `byte[]`, a `String` naming a
/// failure, or null. The arrays are arguments, rooted on the caller's stack.
fn take0(vm: &mut Vm, args: &[Value]) -> VmResult<Option<Value>> {
    let (ids, handles, payloads) = (obj(args, 0)?, obj(args, 1)?, obj(args, 2)?);
    let capacity = vm.heap.array(ids)?.len();
    // An idle loop waits here for ever, so other threads run meanwhile.
    let mut taken: std::collections::VecDeque<Completion> =
        vm.blocking(|| reactor::take(capacity)).into();
    let mut n = 0;
    while let Some(mut c) = taken.pop_front() {
        too_big_for_the_heap(vm, &mut c);
        // Making a payload can fail for lack of memory, and what was taken
        // must not be lost: the dispatcher goes on with what it has and takes
        // the rest again.
        let payload = match payload_of(vm, &c.outcome) {
            Ok(payload) => payload,
            Err(e) => {
                let mut rest = vec![c];
                rest.extend(taken);
                reactor::untake(rest);
                if n == 0 {
                    return Err(e);
                }
                break;
            }
        };
        set_long(vm, ids, n, c.id as i64)?;
        set_long(vm, handles, n, c.handle as i64)?;
        if let Array::Ref(slots) = vm.heap.array_mut(payloads)? {
            slots[n] = payload;
        }
        n += 1;
    }
    ret_int(n as i32)
}

/// A body the heap can never hold fails its stage, and its connection, with the
/// stream cut: taking it again would wedge the loop for good.
fn too_big_for_the_heap(vm: &Vm, c: &mut Completion) {
    if let Outcome::Bytes(bytes) = &c.outcome
        && bytes.len() > vm.heap.limit()
    {
        let _ = net::abort(c.handle);
        c.outcome = Outcome::Failed("more to read than the heap holds".into());
    }
}

fn set_long(vm: &mut Vm, array: Ref, i: usize, value: i64) -> VmResult<()> {
    if let Array::Long(slots) = vm.heap.array_mut(array)? {
        slots[i] = value;
    }
    Ok(())
}

fn payload_of(vm: &mut Vm, outcome: &Outcome) -> VmResult<Option<Ref>> {
    match outcome {
        Outcome::Done => Ok(None),
        Outcome::Bytes(bytes) => {
            let array = vm.new_array_of("B", bytes.len() as i32)?;
            if let Array::Byte(slots) = vm.heap.array_mut(array)? {
                for (slot, &b) in slots.iter_mut().zip(bytes) {
                    *slot = b as i8;
                }
            }
            Ok(Some(array))
        }
        Outcome::Failed(text) => vm.new_string(text).map(Some),
    }
}
