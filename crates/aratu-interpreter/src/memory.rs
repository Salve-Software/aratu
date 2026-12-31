//! Loads and stores.

mod atomic;
mod lanes;
pub(crate) mod ordered;
mod pair;

use crate::cpu::{Cpu, ZERO, read_from, written_to};
use crate::decode::Here;
use crate::op::{Op, Run, Word, straight};
use crate::whole::register::extended;

const BEFORE: u8 = 8;
const AFTER: u8 = 9;

trait Value: Copy + 'static {
    fn widen(self) -> u64;
    fn narrow(value: u64) -> Self;
}

macro_rules! values {
    ($($kind:ty),+) => {$(
        impl Value for $kind {
            fn widen(self) -> u64 {
                self as u64
            }

            fn narrow(value: u64) -> Self {
                value as Self
            }
        }
    )+};
}

values!(u8, u16, u32, u64, i8, i16, i32);

#[derive(Clone, Copy)]
#[repr(transparent)]
struct Half<T>(T);

impl<T: Value> Value for Half<T> {
    fn widen(self) -> u64 {
        self.0.widen() & 0xffff_ffff
    }

    fn narrow(value: u64) -> Self {
        Self(T::narrow(value))
    }
}

trait Part: Copy + 'static {
    fn widen(self) -> u128;
    fn narrow(value: u128) -> Self;
}

macro_rules! parts {
    ($($kind:ty),+) => {$(
        impl Part for $kind {
            fn widen(self) -> u128 {
                self as u128
            }

            fn narrow(value: u128) -> Self {
                value as Self
            }
        }
    )+};
}

parts!(u8, u16, u32, u64, u128);

#[inline]
fn read<T: Copy>(at: u64) -> T {
    // SAFETY: a program is loaded for code that is right to read here, as if it were not data.
    unsafe { (at as *const T).read_unaligned() }
}

#[inline]
fn write<T: Copy>(at: u64, value: T) {
    // SAFETY: a program is loaded for code that is right to write here, as if it were not data.
    unsafe { (at as *mut T).write_unaligned(value) }
}

#[inline]
fn place<const IS_NEAR: bool>(cpu: &mut Cpu, op: &Op) -> u64 {
    let base = cpu.x(op.n);
    if IS_NEAR {
        return base.wrapping_add(op.number);
    }
    match op.kind {
        BEFORE => {
            let at = base.wrapping_add(op.number);
            cpu.set(op.n, at);
            at
        }
        AFTER => {
            cpu.set(op.n, base.wrapping_add(op.number));
            base
        }
        kind => base.wrapping_add(extended(cpu.x(op.m), kind) << op.shift),
    }
}

fn load<T: Value, const IS_NEAR: bool>(cpu: &mut Cpu, op: &Op) {
    let at = place::<IS_NEAR>(cpu, op);
    cpu.set(op.d, read::<T>(at).widen());
}

fn store<T: Value, const IS_NEAR: bool>(cpu: &mut Cpu, op: &Op) {
    let value = T::narrow(cpu.x(op.d));
    write(place::<IS_NEAR>(cpu, op), value);
}

fn load_vector<T: Part, const IS_NEAR: bool>(cpu: &mut Cpu, op: &Op) {
    let at = place::<IS_NEAR>(cpu, op);
    cpu.set_v(op.d, read::<T>(at).widen());
}

fn store_vector<T: Part, const IS_NEAR: bool>(cpu: &mut Cpu, op: &Op) {
    let value = T::narrow(cpu.v(op.d));
    write(place::<IS_NEAR>(cpu, op), value);
}

fn load_ahead(_: &mut Cpu, _: &Op) {}

pub(crate) fn decode(word: Word, here: Here) -> Option<Op> {
    let is_vector = word.has(26);
    match word.bits(29, 27) {
        0b001 if is_vector => lanes::decode(word),
        0b001 => ordered::decode(word),
        0b011 if !word.has(25) && !word.has(24) => literal(word, here),
        0b011 if !is_vector && word.has(24) && !word.has(21) && word.bits(11, 10) == 0 => {
            ordered::decode_near(word)
        }
        0b101 if !word.has(25) => pair::decode(word),
        0b111 if !word.has(25) => one_register(word),
        _ => None,
    }
}

fn one_register(word: Word) -> Option<Op> {
    let mut op = Op {
        n: word.n(),
        ..Op::new(load_ahead)
    };
    if word.has(24) {
        let scale = scale_of(word);
        op.number = u64::from(word.bits(21, 10)) << scale;
        return with_access::<true>(word, op);
    }
    if !word.has(21) {
        op.number = word.signed(20, 12) as u64;
        op.kind = match word.bits(11, 10) {
            0b00 => return with_access::<true>(word, op),
            0b01 => AFTER,
            0b11 => BEFORE,
            _ => return None,
        };
        return with_access::<false>(word, op);
    }
    match word.bits(11, 10) {
        0b00 if !word.has(26) => atomic::decode(word),
        0b10 => {
            op.m = read_from(word.m());
            op.kind = word.bits(15, 13) as u8;
            op.shift = if word.has(12) {
                scale_of(word) as u8
            } else {
                0
            };
            with_access::<false>(word, op)
        }
        _ => None,
    }
}

fn scale_of(word: Word) -> u32 {
    let is_whole_vector = word.has(26) && word.has(23);
    if is_whole_vector {
        4
    } else {
        word.bits(31, 30)
    }
}

fn with_access<const IS_NEAR: bool>(word: Word, mut op: Op) -> Option<Op> {
    let what = word.bits(23, 22);
    if word.has(26) {
        op.d = word.d();
        op.run = vector_access::<IS_NEAR>(scale_of(word), word.has(22));
        return Some(op);
    }
    op.d = if what == 0 {
        read_from(word.d())
    } else {
        written_to(word.d())
    };
    op.run = match (what, word.bits(31, 30)) {
        (0, 0) => straight(store::<u8, IS_NEAR>),
        (0, 1) => straight(store::<u16, IS_NEAR>),
        (0, 2) => straight(store::<u32, IS_NEAR>),
        (0, _) => straight(store::<u64, IS_NEAR>),
        (1, 0) => straight(load::<u8, IS_NEAR>),
        (1, 1) => straight(load::<u16, IS_NEAR>),
        (1, 2) => straight(load::<u32, IS_NEAR>),
        (1, _) => straight(load::<u64, IS_NEAR>),
        (2, 0) => straight(load::<i8, IS_NEAR>),
        (2, 1) => straight(load::<i16, IS_NEAR>),
        (2, 2) => straight(load::<i32, IS_NEAR>),
        (2, _) => straight(load_ahead),
        (3, 0) => straight(load::<Half<i8>, IS_NEAR>),
        (3, 1) => straight(load::<Half<i16>, IS_NEAR>),
        _ => return None,
    };
    Some(op)
}

fn vector_access<const IS_NEAR: bool>(scale: u32, is_load: bool) -> Run {
    match (is_load, scale) {
        (true, 0) => straight(load_vector::<u8, IS_NEAR>),
        (true, 1) => straight(load_vector::<u16, IS_NEAR>),
        (true, 2) => straight(load_vector::<u32, IS_NEAR>),
        (true, 3) => straight(load_vector::<u64, IS_NEAR>),
        (true, _) => straight(load_vector::<u128, IS_NEAR>),
        (false, 0) => straight(store_vector::<u8, IS_NEAR>),
        (false, 1) => straight(store_vector::<u16, IS_NEAR>),
        (false, 2) => straight(store_vector::<u32, IS_NEAR>),
        (false, 3) => straight(store_vector::<u64, IS_NEAR>),
        (false, _) => straight(store_vector::<u128, IS_NEAR>),
    }
}

fn literal(word: Word, here: Here) -> Option<Op> {
    let mut op = Op {
        n: ZERO,
        number: here.address().wrapping_add_signed(4 * word.signed(23, 5)),
        ..Op::new(load_ahead)
    };
    let size = word.bits(31, 30);
    if word.has(26) {
        op.d = word.d();
        op.run = vector_access::<true>(size + 2, true);
        return (size < 3).then_some(op);
    }
    op.d = written_to(word.d());
    match size {
        0 => op.run = straight(load::<u32, true>),
        1 => op.run = straight(load::<u64, true>),
        2 => op.run = straight(load::<i32, true>),
        _ => {}
    }
    Some(op)
}
