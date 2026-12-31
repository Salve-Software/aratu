//! Jumps, calls and returns.

use std::ptr;
use std::sync::atomic::{Ordering, fence};

use crate::bridge;
use crate::cpu::{Cpu, Flags, LINK, STACK, read_from, written_to};
use crate::decode::Here;
use crate::op::{At, Op, Run, Word};
use crate::program::Slot;

const NO_EFFECT: u32 = 0xd503_201f;
const BARRIER: u32 = 0xd503_3000;
const TRAP: u32 = 0b110_1010_0001;
const THREAD: u32 = 0xd53b_d040;
const THREAD_TO_READ: u32 = 0xd53b_d060;
const FLAGS_READ: u32 = 0xd53b_4200;
const FLAGS_WRITTEN: u32 = 0xd51b_4200;

const JUMPS: [Run; 16] = [
    jump_if::<0>,
    jump_if::<1>,
    jump_if::<2>,
    jump_if::<3>,
    jump_if::<4>,
    jump_if::<5>,
    jump_if::<6>,
    jump_if::<7>,
    jump_if::<8>,
    jump_if::<9>,
    jump_if::<10>,
    jump_if::<11>,
    jump_if::<12>,
    jump_if::<13>,
    jump_if::<14>,
    jump_if::<15>,
];

fn jump(cpu: &mut Cpu, at: At) -> At {
    go(cpu, at, true)
}

fn jump_if<const CONDITION: usize>(cpu: &mut Cpu, at: At) -> At {
    go(cpu, at, cpu.flags.has::<CONDITION>())
}

fn jump_if_zero<const IS_WIDE: bool, const IS_ZERO: bool>(cpu: &mut Cpu, at: At) -> At {
    let value = cpu.x(at.op().n);
    let is_zero = if IS_WIDE {
        value == 0
    } else {
        value as u32 == 0
    };
    go(cpu, at, is_zero == IS_ZERO)
}

fn jump_if_bit<const IS_SET: bool>(cpu: &mut Cpu, at: At) -> At {
    let op = at.op();
    go(cpu, at, (cpu.x(op.n) >> op.shift & 1 == 1) == IS_SET)
}

#[inline]
fn go(cpu: &mut Cpu, at: At, is_taken: bool) -> At {
    let away = at.op().number;
    let to = if is_taken { at.away(away) } else { at.next() };
    let is_back = to.address() <= at.address();
    if is_back { to } else { to.go_on(cpu) }
}

fn call(cpu: &mut Cpu, at: At) -> At {
    bridge::leave(cpu, at, at.op().number);
    at.next()
}

fn call_inside(cpu: &mut Cpu, at: At) -> At {
    cpu.set(LINK, at.next().address());
    at.away(at.op().number)
}

fn call_function(cpu: &mut Cpu, at: At) -> At {
    cpu.set(LINK, at.next().address());
    function_of(at.op()).first()
}

fn function_of(op: &Op) -> &'static Slot {
    // SAFETY: `to_function` wrote it, and a function is there for as long as the process.
    unsafe { &*(op.number as *const Slot) }
}

fn call_register(cpu: &mut Cpu, at: At) -> At {
    let to = cpu.x(at.op().n);
    if let Some(function) = bridge::function_behind(to) {
        cpu.set(LINK, at.next().address());
        return function;
    }
    bridge::leave(cpu, at, to);
    at.next()
}

fn jump_away(cpu: &mut Cpu, at: At) -> At {
    go_to(cpu, at, at.op().number)
}

fn jump_to_function(_: &mut Cpu, at: At) -> At {
    function_of(at.op()).first()
}

// By a table of the function, or on to another one that takes the place of this one.
fn jump_to_register(cpu: &mut Cpu, at: At) -> At {
    let op = at.op();
    let to = cpu.x(op.n);
    let (index, count) = (op.number >> 32, op.number & 0xffff_ffff);
    let start = at.away(index.wrapping_neg());
    let place = to.wrapping_sub(start.address()) / 4;
    if place < count {
        start.away(place)
    } else {
        go_to(cpu, at, to)
    }
}

fn go_to(cpu: &mut Cpu, at: At, to: u64) -> At {
    if let Some(function) = bridge::function_behind(to) {
        return function;
    }
    let back = cpu.x(LINK);
    bridge::leave(cpu, at, to);
    go_back(cpu, back)
}

fn return_to(cpu: &mut Cpu, at: At) -> At {
    let back = cpu.x(at.op().n);
    go_back(cpu, back)
}

// A function that was called from here has the next operation as its way back, and not an instruction.
fn go_back(cpu: &mut Cpu, back: u64) -> At {
    if cpu.end == [back, cpu.x(STACK)] {
        At::END
    } else {
        At::from_address(back)
    }
}

fn nothing(_: &mut Cpu, _: &Op) {}

fn wait_for_others(_: &mut Cpu, _: &Op) {
    fence(Ordering::SeqCst);
}

fn trap(_: &mut Cpu, _: &Op) {
    std::process::abort();
}

fn read_thread_pointer(cpu: &mut Cpu, op: &Op) {
    cpu.set(op.d, bridge::thread_pointer(op.kind == 1));
}

fn read_flags(cpu: &mut Cpu, op: &Op) {
    cpu.set(op.d, cpu.flags.0);
}

fn write_flags(cpu: &mut Cpu, op: &Op) {
    cpu.flags = Flags(cpu.x(op.n) & 0xf << 28);
}

pub(crate) fn decode(word: Word, here: Here) -> Option<Op> {
    if is_direct(word) {
        return direct(word, here);
    }
    if matches!(word.bits(30, 25), 0b011010 | 0b011011) {
        return on_register(word, here);
    }
    if word.bits(31, 24) == 0b0101_0100 && !word.has(4) {
        return inside(JUMPS[word.bits(3, 0) as usize], word.signed(23, 5), here);
    }
    if word.bits(31, 24) == 0b1101_0110 {
        return to_register(word, here);
    }
    match word.0 {
        given if given >> 21 == TRAP => Some(Op::new(trap)),
        given if given & !0xfe0 == NO_EFFECT => Some(Op::new(nothing)),
        given if given & !0xfff == BARRIER => Some(Op::new(wait_for_others)),
        given if matches!(given & !0x1f, THREAD | THREAD_TO_READ) => Some(Op {
            d: written_to(word.d()),
            kind: (given & !0x1f == THREAD_TO_READ).into(),
            ..Op::new(read_thread_pointer)
        }),
        given if given & !0x1f == FLAGS_READ => Some(Op {
            d: written_to(word.d()),
            ..Op::new(read_flags)
        }),
        given if given & !0x1f == FLAGS_WRITTEN => Some(Op {
            n: read_from(word.d()),
            ..Op::new(write_flags)
        }),
        _ => None,
    }
}

pub(crate) fn is_direct(word: Word) -> bool {
    word.bits(30, 26) == 0b00101
}

pub(crate) fn to_address(word: Word, to: u64) -> Op {
    let is_call = word.has(31);
    Op {
        number: to,
        ..Op::with(if is_call { call } else { jump_away })
    }
}

pub(crate) fn to_function(word: Word, function: &'static Slot) -> Op {
    let is_call = word.has(31);
    Op {
        number: ptr::from_ref(function) as u64,
        ..Op::with(if is_call {
            call_function
        } else {
            jump_to_function
        })
    }
}

fn direct(word: Word, here: Here) -> Option<Op> {
    let (is_call, away) = (word.has(31), word.signed(25, 0));
    if here.leads_away {
        return Some(to_address(word, 0));
    }
    if let Some(at) = here.at.filter(|_| is_call) {
        return Some(to_address(word, at.wrapping_add_signed(4 * away)));
    }
    inside(if is_call { call_inside } else { jump }, away, here)
}

fn inside(run: Run, away: i64, here: Here) -> Option<Op> {
    here.has(away).then(|| Op {
        number: away as u64,
        ..Op::with(run)
    })
}

fn on_register(word: Word, here: Here) -> Option<Op> {
    let is_bit = word.has(25);
    let away = if is_bit {
        word.signed(18, 5)
    } else {
        word.signed(23, 5)
    };
    let run: Run = match (is_bit, word.has(24)) {
        (true, true) => jump_if_bit::<true>,
        (true, false) => jump_if_bit::<false>,
        (false, false) => word.by_width(jump_if_zero::<true, true>, jump_if_zero::<false, true>),
        (false, true) => word.by_width(jump_if_zero::<true, false>, jump_if_zero::<false, false>),
    };
    let mut op = inside(run, away, here)?;
    op.n = read_from(word.d());
    op.shift = (word.bits(31, 31) << 5 | word.bits(23, 19)) as u8;
    Some(op)
}

fn to_register(word: Word, here: Here) -> Option<Op> {
    if word.bits(20, 10) != 0b111_1100_0000 || word.bits(4, 0) != 0 {
        return None;
    }
    let run: Run = match word.bits(23, 21) {
        0 => jump_to_register,
        1 => call_register,
        2 => return_to,
        _ => return None,
    };
    Some(Op {
        n: read_from(word.n()),
        number: (here.index as u64) << 32 | here.count as u64,
        ..Op::with(run)
    })
}
