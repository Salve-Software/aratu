//! From the program into a function that came as data, and out of it again.

pub(crate) mod calls;
pub(crate) mod room;

use std::arch::{asm, naked_asm};
use std::collections::BTreeMap;
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::cpu::{Cpu, Flags, LINK, STACK};
use crate::op::At;
use crate::program::{self, Program, Slot};
use room::{Before, Room};

const ENTRIES: usize = Program::MOST_ENTRIES;
const ENTRY: u64 = 8;
const FRAME: u8 = 29;
const ENTERED: u8 = 17;

static FUNCTIONS: [AtomicPtr<Slot>; ENTRIES] = [const { AtomicPtr::new(ptr::null_mut()) }; ENTRIES];
static TAKEN: Mutex<BTreeMap<usize, usize>> = Mutex::new(BTreeMap::new());

#[repr(C)]
struct Given {
    frame: [u64; 2],
    x: [u64; 9],
    entered: u64,
    v: [u128; 8],
}

#[repr(C)]
struct Call {
    cpu: Cpu,
    before: Before,
}

pub(crate) fn entry_of(function: &'static Slot) -> Option<u64> {
    let mut taken = TAKEN.lock().unwrap_or_else(PoisonError::into_inner);
    let next = taken.len();
    let number = *taken.entry(ptr::from_ref(function).addr()).or_insert(next);
    let place = FUNCTIONS.get(number)?;
    place.store(ptr::from_ref(function).cast_mut(), Ordering::Release);
    Some(first_entry() + number as u64 * ENTRY)
}

#[inline]
pub(crate) fn function_behind(address: u64) -> Option<At> {
    let away = address.wrapping_sub(first_entry());
    Some(slot((away / ENTRY) as usize)?.first())
}

#[inline]
fn slot(entry: usize) -> Option<&'static Slot> {
    let slot = FUNCTIONS.get(entry)?.load(Ordering::Acquire);
    // SAFETY: `entry_of` keeps nothing but functions there, which are never gone.
    unsafe { slot.as_ref() }
}

pub(crate) fn leave(cpu: &mut Cpu, at: At, to: u64) {
    cpu.left = at.address();
    // SAFETY: the function that runs calls this address itself, with these registers.
    unsafe { call_program(cpu, to) }
}

pub(crate) fn thread_pointer(is_to_read: bool) -> u64 {
    let pointer: u64;
    // SAFETY: it only reads which thread this is.
    unsafe {
        if is_to_read {
            asm!("mrs {}, TPIDRRO_EL0", out(reg) pointer, options(nomem, nostack));
        } else {
            asm!("mrs {}, TPIDR_EL0", out(reg) pointer, options(nomem, nostack));
        }
    }
    pointer
}

// A difference is the sum with all bits of `b` turned, and a carry.
#[inline]
pub(crate) fn sum<const IS_WIDE: bool>(a: u64, b: u64, carry: bool) -> (u64, Flags) {
    let (sum, flags): (u64, u64);
    macro_rules! add {
        ($instruction:literal) => {
            asm!("cmp {carry}, #1", $instruction, "mrs {flags}, nzcv", a = in(reg) a, b = in(reg) b,
                carry = in(reg) u64::from(carry), sum = lateout(reg) sum, flags = lateout(reg) flags,
                options(pure, nomem, nostack))
        };
    }
    // SAFETY: it only adds numbers, and reads what the processor says of that.
    unsafe {
        if IS_WIDE {
            add!("adcs {sum}, {a}, {b}");
        } else {
            add!("adcs {sum:w}, {a:w}, {b:w}");
        }
    }
    (sum, Flags(flags))
}

fn first_entry() -> u64 {
    entries as *const () as u64
}

unsafe extern "C" fn begin(given: *const Given) -> *mut Cpu {
    let room = room::of_this_thread();
    // SAFETY: `enter` wrote what is given, and the room is this thread's, which waits for the call.
    let (given, room) = unsafe { (&*given, &*room) };
    let before = room.make();
    let at = (room.top() - size_of::<Call>() as u64) & !63;
    // SAFETY: the room is larger than that, began as zeros, and nobody else has this part of it. A call is only numbers.
    let call = unsafe { &mut *(at as *mut Call) };
    call.before = before;
    let cpu = &mut call.cpu;
    cpu.begin(room);
    for (name, value) in (0..).zip(given.x) {
        cpu.set(name, value);
    }
    for (name, value) in (0..).zip(given.v) {
        cpu.set_v(name, value);
    }
    let [frame, back] = given.frame;
    let stack = ptr::from_ref(given).wrapping_add(1) as u64;
    for (name, value) in [
        (FRAME, frame),
        (LINK, back),
        (STACK, stack),
        (ENTERED, given.entered),
    ] {
        cpu.set(name, value);
    }
    cpu.end = [back, stack];
    cpu
}

unsafe extern "C" fn run(call: *mut Call) {
    // SAFETY: `begin` made it for this call alone.
    let call = unsafe { &mut *call };
    let number = (call.cpu.x(ENTERED) - first_entry()) / ENTRY;
    let slot = slot(number as usize);
    let first = slot
        .expect("only entries that were given are called")
        .first();
    program::run(&mut call.cpu, first);
    // SAFETY: `begin` gave it the room of this thread.
    unsafe { &*call.cpu.room() }.give_back(call.before);
}

#[unsafe(naked)]
unsafe extern "C" fn call_program(cpu: *mut Cpu, to: u64) {
    naked_asm!(
        "stp x29, x30, [sp, #-32]!",
        "stp x19, x20, [sp, #16]",
        "mov x29, sp",
        "mov x19, x0",
        "mov x16, x1",
        "mov x9, sp",
        "str x9, [x19, {own_stack}]",
        "ldr x10, [x19, {room}]",
        "str x9, [x10]",
        "str x19, [x10, {running}]",
        "add x10, x19, {vectors}",
        "ldp q0, q1, [x10]",
        "ldp q2, q3, [x10, #32]",
        "ldp q4, q5, [x10, #64]",
        "ldp q6, q7, [x10, #96]",
        "ldr x9, [x19, #248]",
        "ldp x0, x1, [x19]",
        "ldp x2, x3, [x19, #16]",
        "ldp x4, x5, [x19, #32]",
        "ldp x6, x7, [x19, #48]",
        "ldr x8, [x19, #64]",
        "ldr x29, [x19, #232]",
        "mov sp, x9",
        "ldr x9, [x19, #72]",
        "blr x16",
        "stp x0, x1, [x19]",
        "stp x2, x3, [x19, #16]",
        "stp x4, x5, [x19, #32]",
        "stp x6, x7, [x19, #48]",
        "str x8, [x19, #64]",
        "add x10, x19, {vectors}",
        "stp q0, q1, [x10]",
        "stp q2, q3, [x10, #32]",
        "stp q4, q5, [x10, #64]",
        "stp q6, q7, [x10, #96]",
        "ldr x9, [x19, {own_stack}]",
        "mov sp, x9",
        "ldp x19, x20, [sp, #16]",
        "ldp x29, x30, [sp], #32",
        "ret",
        own_stack = const Cpu::OWN_STACK,
        room = const Cpu::ROOM,
        running = const Room::RUNNING,
        vectors = const Cpu::VECTORS,
    )
}

// Each entry goes on with its own address, which tells the function that was called.
#[unsafe(naked)]
unsafe extern "C" fn entries() {
    naked_asm!(
        ".rept {count}",
        "adr x17, .",
        "b {enter}",
        ".endr",
        count = const ENTRIES,
        enter = sym enter,
    )
}

#[unsafe(naked)]
unsafe extern "C" fn enter() {
    naked_asm!(
        "stp x29, x30, [sp, #-224]!",
        "mov x29, sp",
        "stp x0, x1, [sp, #16]",
        "stp x2, x3, [sp, #32]",
        "stp x4, x5, [sp, #48]",
        "stp x6, x7, [sp, #64]",
        "stp x8, x17, [sp, #80]",
        "stp q0, q1, [sp, #96]",
        "stp q2, q3, [sp, #128]",
        "stp q4, q5, [sp, #160]",
        "stp q6, q7, [sp, #192]",
        "mov x0, sp",
        "bl {begin}",
        "ldp x10, x11, [sp]",
        "sub x9, x0, #32",
        "stp x19, x20, [x9]",
        "stp x10, x11, [x9, #16]",
        "add x20, sp, #224",
        "mov x19, x0",
        "add x29, x9, #16",
        "mov sp, x9",
        "bl {run}",
        "add x10, x19, {vectors}",
        "ldp q0, q1, [x10]",
        "ldp q2, q3, [x10, #32]",
        "ldp q4, q5, [x10, #64]",
        "ldp q6, q7, [x10, #96]",
        "ldp x0, x1, [x19]",
        "ldp x2, x3, [x19, #16]",
        "ldp x4, x5, [x19, #32]",
        "ldp x6, x7, [x19, #48]",
        "ldr x8, [x19, #64]",
        "mov x9, x20",
        "ldp x29, x30, [sp, #16]",
        "ldp x19, x20, [sp]",
        "mov sp, x9",
        "ret",
        begin = sym begin,
        run = sym run,
        vectors = const Cpu::VECTORS,
    )
}
