//! Another processor cannot call these functions: there a program is only looked at.

use crate::cpu::Cpu;
use crate::op::At;
use crate::program::Slot;

pub(crate) const ENTRIES: usize = 0;

pub(crate) mod room {
    pub(crate) struct Room;
}

pub(crate) fn entry_of(_: &'static Slot) -> Option<u64> {
    None
}

pub(crate) fn function_behind(_: u64) -> Option<At> {
    None
}

pub(crate) fn leave(_: &mut Cpu, _: u64) {
    unreachable!("a program begins only on its own processor")
}

pub(crate) fn thread_pointer(_: bool) -> u64 {
    unreachable!("a program begins only on its own processor")
}
