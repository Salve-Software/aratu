//! Another processor cannot call these functions: there a program is only looked at.

use crate::cpu::{Cpu, Flags};
use crate::op::At;
use crate::program::Slot;

pub(crate) mod room {
    pub(crate) struct Room;
}

pub(crate) mod calls {
    use crate::program::WayBack;

    pub(crate) fn ways_back(_: usize) -> Vec<WayBack> {
        Vec::new()
    }
}

pub(crate) fn entry_of(_: &'static Slot) -> Option<u64> {
    None
}

pub(crate) fn function_behind(_: u64) -> Option<At> {
    None
}

pub(crate) fn leave(_: &mut Cpu, _: At, _: u64) {
    unreachable!("a program begins only on its own processor")
}

pub(crate) fn sum<const IS_WIDE: bool>(_: u64, _: u64, _: bool) -> (u64, Flags) {
    unreachable!("a program begins only on its own processor")
}

pub(crate) fn thread_pointer(_: bool) -> u64 {
    unreachable!("a program begins only on its own processor")
}
