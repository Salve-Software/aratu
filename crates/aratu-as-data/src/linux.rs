//! A program of Linux, as its loader sees it.

use std::ffi::c_int;
use std::ptr;

use crate::{Texts, read};

type First = unsafe extern "C" fn(c_int, Texts, Texts);

const HEADER: usize = 64;

unsafe extern "C" {
    fn getauxval(kind: u64) -> u64;
}

// The system tells where the program lists its parts, which is right after its header.
pub(crate) fn program() -> *const u8 {
    const PARTS: u64 = 3;
    // SAFETY: any kind may be asked for.
    let parts = unsafe { getauxval(PARTS) } as usize;
    ptr::with_exposed_provenance(parts - HEADER)
}

// The system calls some of its functions before `main`, as the one of the standard library that keeps the arguments.
pub(crate) unsafe fn prepare(
    program: *const u8,
    (count, arguments, environment): (c_int, Texts, Texts),
) {
    const COUNT_OF_PARTS: usize = 0x38;
    const SIZE_OF_PART: usize = 56;
    const DYNAMIC: u32 = 2;
    const FIRST: u64 = 25;
    const SIZE_OF_FIRST: u64 = 27;
    // SAFETY: a program tells of itself in this way, by places from where it begins.
    unsafe {
        let count_of_parts = usize::from(read::<u16>(program, COUNT_OF_PARTS));
        let mut parts = (0..count_of_parts).map(|part| HEADER + part * SIZE_OF_PART);
        let table = parts.find(|part| read::<u32>(program, *part) == DYNAMIC);
        let table = read::<u64>(program, table.expect("a table") + 16) as usize;
        let told = |kind: u64| {
            let mut entries = (0..).map(|entry| table + entry * 16);
            let entry = entries.find(|entry| [0, kind].contains(&read(program, *entry)));
            read::<u64>(program, entry.expect("an end") + 8) as usize
        };
        let (first, size) = (told(FIRST), told(SIZE_OF_FIRST));
        for place in (first..first + size).step_by(size_of::<First>()) {
            read::<First>(program, place)(count, arguments, environment);
        }
    }
}
