//! From the program into a function that came as data, and out of it again.

use std::arch::{asm, naked_asm};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::mem::MaybeUninit;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::cpu::{Cpu, LINK, STACK};
use crate::op::At;
use crate::program;

pub(crate) const ENTRIES: usize = 4096;
const ENTRY: u64 = 8;
const FRAME: u8 = 29;
const ENTERED: u8 = 17;
const SEGMENT: usize = 256 * 1024;
const LEAST_ROOM: u64 = 16 * 1024;

static FUNCTIONS: [AtomicU64; ENTRIES] = [const { AtomicU64::new(0) }; ENTRIES];
static TAKEN: Mutex<BTreeMap<u64, u64>> = Mutex::new(BTreeMap::new());

// The interpreter has a stack of its own, as that of the thread belongs to the functions that it runs.
#[repr(C)]
pub(crate) struct Room {
    top: Cell<u64>,
    bottom: Cell<u64>,
    segments: RefCell<Vec<Box<[MaybeUninit<u128>]>>>,
}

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
    room_before: [u64; 2],
}

thread_local! {
    static ROOM: Room = const {
        Room {
            top: Cell::new(0),
            bottom: Cell::new(0),
            segments: RefCell::new(Vec::new()),
        }
    };
}

pub(crate) fn entry_of(function: u64) -> Option<u64> {
    let mut taken = TAKEN.lock().unwrap_or_else(PoisonError::into_inner);
    let next = taken.len() as u64;
    let number = *taken.entry(function).or_insert(next);
    let slot = FUNCTIONS.get(number as usize)?;
    slot.store(function, Ordering::Release);
    Some(first_entry() + number * ENTRY)
}

#[inline]
pub(crate) fn function_behind(address: u64) -> Option<At> {
    let away = address.wrapping_sub(first_entry());
    let slot = FUNCTIONS.get((away / ENTRY) as usize)?;
    Some(At::from_address(slot.load(Ordering::Acquire)))
}

pub(crate) fn leave(cpu: &mut Cpu, to: u64) {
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

fn first_entry() -> u64 {
    entries as *const () as u64
}

impl Room {
    fn make(&self) -> [u64; 2] {
        let before = [self.top.get(), self.bottom.get()];
        if self.top.get() - self.bottom.get() < LEAST_ROOM {
            let mut segments = self.segments.borrow_mut();
            segments.push(Box::new_uninit_slice(SEGMENT / size_of::<u128>()));
            let segment = segments.last().expect("it was just added").as_ptr_range();
            self.bottom.set(segment.start as u64);
            self.top.set(segment.end as u64);
        }
        before
    }

    fn give_back(&self, [top, bottom]: [u64; 2]) {
        self.top.set(top);
        self.bottom.set(bottom);
    }
}

unsafe extern "C" fn begin(given: *const Given) -> *mut Cpu {
    let room = ROOM.with(ptr::from_ref);
    // SAFETY: `enter` wrote what is given, and the room is this thread's, which waits for the call.
    let (given, room) = unsafe { (&*given, &*room) };
    let room_before = room.make();
    let mut cpu = Cpu::new(room);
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
    let at = (room.top.get() - size_of::<Call>() as u64) & !63;
    let call = at as *mut Call;
    // SAFETY: the room is larger than that, and nothing else has this part of it.
    unsafe { call.write(Call { cpu, room_before }) };
    call.cast()
}

unsafe extern "C" fn run(call: *mut Call) {
    // SAFETY: `begin` made it for this call alone.
    let call = unsafe { &mut *call };
    let number = (call.cpu.x(ENTERED) - first_entry()) / ENTRY;
    let first = FUNCTIONS[number as usize].load(Ordering::Acquire);
    program::run(&mut call.cpu, At::from_address(first));
    ROOM.with(|room| room.give_back(call.room_before));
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
