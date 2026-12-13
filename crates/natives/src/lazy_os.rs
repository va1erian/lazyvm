//! The native of `lazy.internal.os.Layout`: the system's well-known places
//! (`platform::os`), or null where none is installed.

use platform::os::{self, Place};
use vm::{Vm, VmError};

use crate::{int, ret_ref};

const LAYOUT: &str = "lazy/internal/os/Layout";

pub fn register(vm: &mut Vm) {
    vm.register_native(LAYOUT, "place0", "(I)Ljava/lang/String;", |vm, a| {
        let place = Place::from_index(int(a, 0)?)
            .ok_or_else(|| VmError::exception("java/lang/IllegalArgumentException", "place"))?;
        match os::place(place) {
            Some(path) => ret_ref(Some(vm.new_string(path)?)),
            None => ret_ref(None),
        }
    });
}
