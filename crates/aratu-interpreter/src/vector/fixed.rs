//! Whole numbers whose last bits stand for fractions, to floats and back.

use crate::cpu::{Cpu, read_from, written_to};
use crate::op::{Op, Word};

const SINGLE: u32 = 0;
const DOUBLE: u32 = 1;

fn to_fixed<const IS_WIDE: bool, const IS_SIGNED: bool>(cpu: &mut Cpu, op: &Op) {
    let value = cpu.v(op.n);
    let value = if op.kind == 0 {
        f64::from(f32::from_bits(value as u32))
    } else {
        f64::from_bits(value as u64)
    };
    let value = value * power_of_two(op.shift.into());
    cpu.put::<IS_WIDE>(op.d, whole_of::<IS_WIDE, IS_SIGNED>(value));
}

fn from_fixed<const IS_WIDE: bool, const IS_SIGNED: bool>(cpu: &mut Cpu, op: &Op) {
    let value = cpu.x(op.n);
    let value = match (IS_WIDE, IS_SIGNED) {
        (true, true) => i128::from(value as i64),
        (true, false) => i128::from(value),
        (false, true) => i128::from(value as i32),
        (false, false) => i128::from(value as u32),
    };
    let scale = power_of_two(-i32::from(op.shift));
    let bits = if op.kind == 0 {
        u128::from((value as f32 * scale as f32).to_bits())
    } else {
        u128::from((value as f64 * scale).to_bits())
    };
    cpu.set_v(op.d, bits);
}

pub(super) fn decode(word: Word) -> Option<Op> {
    let kind = word.bits(23, 22);
    if kind != SINGLE && kind != DOUBLE {
        return None;
    }
    let mut op = Op {
        d: word.d(),
        n: word.n(),
        kind: kind as u8,
        shift: 64 - word.bits(15, 10) as u8,
        ..Op::new(from_fixed::<true, true>)
    };
    op.run = match word.bits(20, 16) {
        0b00_010 => word.of_width(from_fixed::<true, true>, from_fixed::<false, true>),
        0b00_011 => word.of_width(from_fixed::<true, false>, from_fixed::<false, false>),
        0b11_000 => word.of_width(to_fixed::<true, true>, to_fixed::<false, true>),
        0b11_001 => word.of_width(to_fixed::<true, false>, to_fixed::<false, false>),
        _ => return None,
    };
    if word.has(20) {
        op.d = written_to(word.d());
    } else {
        op.n = read_from(word.n());
    }
    Some(op)
}

pub(super) fn power_of_two(exponent: i32) -> f64 {
    f64::from_bits(((1023 + exponent) as u64) << 52)
}

pub(super) fn whole_of<const IS_WIDE: bool, const IS_SIGNED: bool>(value: f64) -> u64 {
    match (IS_WIDE, IS_SIGNED) {
        (true, true) => value as i64 as u64,
        (true, false) => value as u64,
        (false, true) => value as i32 as u64,
        (false, false) => (value as u32).into(),
    }
}
