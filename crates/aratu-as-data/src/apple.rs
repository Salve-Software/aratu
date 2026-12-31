//! A program of Apple's systems, as their loader sees it.

use std::ffi::{c_char, c_int, c_void};

use crate::{Texts, read};

unsafe extern "C" {
    fn _dyld_get_image_header(number: u32) -> *const u8;
    fn dlopen(name: *const c_char, how: c_int) -> *mut c_void;
}

pub(crate) fn program() -> *const u8 {
    const KIND: usize = 12;
    const PROGRAM: u32 = 2;
    let is_it = |header: &*const u8| {
        // SAFETY: each header has its kind there.
        let kind: u32 = unsafe { read(*header, KIND) };
        kind == PROGRAM
    };
    // SAFETY: the program is one of what is loaded, and any number may be asked for until it is found.
    let mut headers = (0..).map(|number| unsafe { _dyld_get_image_header(number) });
    headers.find(is_it).expect("the program")
}

// The system prepares the libraries of a program before its `main`, and this comes before all of them.
pub(crate) unsafe fn prepare(program: *const u8, _: (c_int, Texts, Texts)) {
    const COUNT_OF_COMMANDS: usize = 16;
    const FIRST_COMMAND: usize = 32;
    const LIBRARIES: [u32; 3] = [0xc, 0x8000_0018, 0x8000_001f];
    const NOW: c_int = 2;
    let mut at = FIRST_COMMAND;
    // SAFETY: the header of a program lists what it loads this way, and the system has loaded all of it.
    unsafe {
        for _ in 0..read::<u32>(program, COUNT_OF_COMMANDS) {
            if LIBRARIES.contains(&read(program, at)) {
                let name = at + read::<u32>(program, at + 8) as usize;
                dlopen(program.add(name).cast(), NOW);
            }
            at += read::<u32>(program, at + 4) as usize;
        }
    }
}
