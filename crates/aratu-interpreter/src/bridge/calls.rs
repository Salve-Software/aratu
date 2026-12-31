//! The calls that a thread is in. Each function keeps where it was called from beside where that is kept of its caller,
//! and one that came as data does it on the same stack, with an operation instead of an address.

use std::arch::asm;
use std::ffi::c_void;
use std::ops::Range;

use super::{Call, call_program, room};
use crate::cpu::Cpu;
use crate::program::WayBack;

const LEAVES: u32 = 0xd63f_0200;

unsafe extern "C" {
    fn pthread_self() -> *mut c_void;
}

pub(crate) fn ways_back(most: usize) -> Vec<WayBack> {
    let mut frame: u64;
    // SAFETY: it only reads where the frame of this function is.
    unsafe { asm!("mov {}, x29", out(reg) frame, options(nomem, nostack)) };
    let (stack, out_of_data) = (stack_of_this_thread(), way_out_of_data());
    // SAFETY: the room is that of this thread.
    let mut running = unsafe { &*room::of_this_thread() }.running();
    let mut ways = Vec::new();
    while ways.len() < most && stack.contains(&frame) && frame.is_multiple_of(8) {
        // SAFETY: it is on the stack of this thread, where a function keeps both.
        let [before, back] = unsafe { *(frame as *const [u64; 2]) };
        if back == out_of_data {
            // SAFETY: whoever runs as data and has left it waits in the room, and so do those before it.
            let Some(call) = (unsafe { running.cast::<Call>().as_ref() }) else {
                break;
            };
            ways.push(WayBack::From(call.cpu.left));
            running = call.before.running;
        } else if back != 0 {
            ways.push(WayBack::To(without_a_signature(back)));
        }
        if before <= frame {
            break;
        }
        frame = before;
    }
    ways
}

// The libraries of a system sign where they go back to, in bits that no address has.
fn without_a_signature(address: u64) -> u64 {
    let mut plain = address;
    // SAFETY: it only clears those bits, and does nothing on a processor that has no signatures.
    unsafe {
        asm!("mov x30, {plain}", "hint #7", "mov {plain}, x30", plain = inout(reg) plain,
            lateout("x30") _, options(nomem, nostack));
    }
    plain
}

fn way_out_of_data() -> u64 {
    let mut word = call_program as unsafe extern "C" fn(*mut Cpu, u64) as *const u32;
    // SAFETY: it is a function of this program, which leaves for another one before it ends.
    unsafe {
        while *word != LEAVES {
            word = word.add(1);
        }
        word.add(1) as u64
    }
}

#[cfg(target_vendor = "apple")]
fn stack_of_this_thread() -> Range<u64> {
    unsafe extern "C" {
        fn pthread_get_stackaddr_np(thread: *mut c_void) -> *mut c_void;
        fn pthread_get_stacksize_np(thread: *mut c_void) -> usize;
    }
    // SAFETY: this thread is there.
    let (end, size) = unsafe {
        let thread = pthread_self();
        (
            pthread_get_stackaddr_np(thread) as u64,
            pthread_get_stacksize_np(thread) as u64,
        )
    };
    end - size..end - 16
}

#[cfg(not(target_vendor = "apple"))]
fn stack_of_this_thread() -> Range<u64> {
    use std::ffi::c_int;
    #[repr(C, align(8))]
    struct About([u8; 64]);
    unsafe extern "C" {
        fn pthread_getattr_np(thread: *mut c_void, about: *mut About) -> c_int;
        fn pthread_attr_getstack(about: *const About, start: *mut u64, size: *mut usize) -> c_int;
        fn pthread_attr_destroy(about: *mut About) -> c_int;
    }
    let (mut about, mut start, mut size) = (About([0; 64]), 0, 0);
    // SAFETY: this thread is there, and what is told of it has as much room as the system wants.
    unsafe {
        if pthread_getattr_np(pthread_self(), &raw mut about) != 0 {
            return 0..0;
        }
        pthread_attr_getstack(&raw const about, &raw mut start, &raw mut size);
        pthread_attr_destroy(&raw mut about);
    }
    start..(start + size as u64).saturating_sub(16)
}
