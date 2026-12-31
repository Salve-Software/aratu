//! Shifts of all lanes by a number that is in the instruction. There are too many of them to have each one ready.

use super::fixed::{power_of_two, whole_of};
use super::lane::{lane, mask, with_lane};
use crate::cpu::Cpu;
use crate::op::{Op, Run, Word, straight};

const ROUNDS: u8 = 1;
const ADDS: u8 = 2;
const TAKES_SIGNED: u8 = 4;
const GIVES_SIGNED: u8 = 8;
const SATURATES: u8 = 16;

fn extended(value: u64, bits: u32, is_signed: bool) -> i128 {
    if is_signed {
        let above = 64 - bits;
        i128::from((value << above) as i64 >> above)
    } else {
        i128::from(value)
    }
}

fn fitted(value: i128, bits: u32, op: &Op) -> u64 {
    if op.a & SATURATES == 0 {
        return value as u64;
    }
    let most = i128::from(mask(bits));
    let (least, most) = if op.a & GIVES_SIGNED != 0 {
        (-(most / 2) - 1, most / 2)
    } else {
        (0, most)
    };
    value.clamp(least, most) as u64
}

fn right_shifted(value: u64, bits: u32, op: &Op) -> i128 {
    let value = extended(value, bits, op.a & TAKES_SIGNED != 0);
    let half = if op.a & ROUNDS != 0 {
        1 << (op.shift - 1)
    } else {
        0
    };
    (value + half) >> op.shift
}

fn each(cpu: &mut Cpu, op: &Op, change: impl Fn(u64, u64, u32) -> u64) {
    let bits = 8 << op.kind;
    let (from, old) = (cpu.v(op.n), cpu.v(op.d));
    let changed = (0..op.m.into()).fold(0, |all, index| {
        let value = change(lane(from, index, bits), lane(old, index, bits), bits);
        with_lane(all, index, bits, value)
    });
    cpu.set_v(op.d, changed);
}

fn right(cpu: &mut Cpu, op: &Op) {
    each(cpu, op, |value, old, bits| {
        let added = if op.a & ADDS != 0 { old } else { 0 };
        (right_shifted(value, bits, op) as u64).wrapping_add(added)
    });
}

fn left(cpu: &mut Cpu, op: &Op) {
    each(cpu, op, |value, _, bits| {
        let value = extended(value, bits, op.a & TAKES_SIGNED != 0);
        fitted(value << op.shift, bits, op)
    });
}

fn insert_from_right(cpu: &mut Cpu, op: &Op) {
    each(cpu, op, |value, old, bits| {
        let kept = !(u128::from(mask(bits)) >> op.shift) as u64;
        old & kept | (u128::from(value) >> op.shift) as u64
    });
}

fn insert_from_left(cpu: &mut Cpu, op: &Op) {
    each(cpu, op, |value, old, _| {
        old & !(u64::MAX << op.shift) | value << op.shift
    });
}

fn narrow(cpu: &mut Cpu, op: &Op) {
    let bits = 8 << op.kind;
    let from = cpu.v(op.n);
    let half = (0..op.m.into()).fold(0, |all, index| {
        let value = right_shifted(lane(from, index, 2 * bits), 2 * bits, op);
        with_lane(all, index, bits, fitted(value, bits, op))
    });
    let is_upper = op.number == 1;
    let old = cpu.v(op.d) & u128::from(u64::MAX);
    cpu.set_v(op.d, if is_upper { old | half << 64 } else { half });
}

fn widen(cpu: &mut Cpu, op: &Op) {
    let bits = 8 << op.kind;
    let from = cpu.v(op.n) >> if op.number == 1 { 64 } else { 0 };
    let wide = (0..64 / bits).fold(0, |all, index| {
        let value = extended(lane(from, index, bits), bits, op.a & TAKES_SIGNED != 0);
        with_lane(all, index, 2 * bits, (value << op.shift) as u64)
    });
    cpu.set_v(op.d, wide);
}

fn from_fixed(cpu: &mut Cpu, op: &Op) {
    let scale = power_of_two(-i32::from(op.shift));
    each(cpu, op, |value, _, bits| {
        let value = extended(value, bits, op.a & TAKES_SIGNED != 0);
        if bits == 32 {
            (value as f32 * scale as f32).to_bits().into()
        } else {
            (value as f64 * scale).to_bits()
        }
    });
}

fn to_fixed(cpu: &mut Cpu, op: &Op) {
    let scale = power_of_two(op.shift.into());
    let is_signed = op.a & TAKES_SIGNED != 0;
    each(cpu, op, |value, _, bits| {
        let is_wide = bits == 64;
        let value = if is_wide {
            f64::from_bits(value)
        } else {
            f64::from(f32::from_bits(value as u32))
        };
        match (is_wide, is_signed) {
            (true, true) => whole_of::<true, true>(value * scale),
            (true, false) => whole_of::<true, false>(value * scale),
            (false, true) => whole_of::<false, true>(value * scale),
            (false, false) => whole_of::<false, false>(value * scale),
        }
    });
}

pub(super) fn decode(word: Word) -> Option<Op> {
    let place = word.bits(22, 16);
    let kind = word.bits(22, 19).checked_ilog2()?;
    let bits = 8 << kind;
    let (is_whole, is_one, is_unsigned) = (word.has(30), word.has(28), word.has(29));
    let (run, flags, is_left): (Run, u8, bool) = match (word.bits(15, 11), is_unsigned) {
        (0b00000, _) => (straight(right), 0, false),
        (0b00010, _) => (straight(right), ADDS, false),
        (0b00100, _) => (straight(right), ROUNDS, false),
        (0b00110, _) => (straight(right), ROUNDS | ADDS, false),
        (0b01000, true) => (straight(insert_from_right), 0, false),
        (0b01010, false) => (straight(left), 0, true),
        (0b01010, true) => (straight(insert_from_left), 0, true),
        (0b01100, true) => (straight(left), SATURATES | TAKES_SIGNED, true),
        (0b01110, true) => (straight(left), SATURATES, true),
        (0b01110, false) => (straight(left), SATURATES | GIVES_SIGNED, true),
        (0b10000, false) if !is_one => (straight(narrow), 0, false),
        (0b10001, false) if !is_one => (straight(narrow), ROUNDS, false),
        (0b10000, true) => (straight(narrow), SATURATES | TAKES_SIGNED, false),
        (0b10001, true) => (straight(narrow), SATURATES | TAKES_SIGNED | ROUNDS, false),
        (0b10010, true) => (straight(narrow), SATURATES, false),
        (0b10010, false) => (straight(narrow), SATURATES | GIVES_SIGNED, false),
        (0b10011, true) => (straight(narrow), SATURATES | ROUNDS, false),
        (0b10011, false) => (straight(narrow), SATURATES | GIVES_SIGNED | ROUNDS, false),
        (0b10100, _) if !is_one => (straight(widen), 0, true),
        (0b11100, _) if kind >= 2 => (straight(from_fixed), 0, false),
        (0b11111, _) if kind >= 2 => (straight(to_fixed), 0, false),
        _ => return None,
    };
    let is_narrow = word.bits(15, 13) == 0b100;
    let lanes = match (is_one, is_whole || is_narrow) {
        (true, _) => 1,
        (false, true) if is_narrow => 64 / bits,
        (false, true) => 128 / bits,
        (false, false) => 64 / bits,
    };
    let is_wider = word.bits(15, 11) == 0b10100;
    let has_all_sizes = matches!(word.bits(15, 11), 0b01100 | 0b01110 | 0b11100 | 0b11111);
    let is_too_small = is_one && !is_narrow && !has_all_sizes && kind != 3;
    let is_too_large = kind == 3 && (is_narrow || is_wider || !is_one && !is_whole);
    if is_too_small || is_too_large {
        return None;
    }
    Some(Op {
        d: word.d(),
        n: word.n(),
        kind: kind as u8,
        shift: if is_left {
            place - bits
        } else {
            2 * bits - place
        } as u8,
        a: flags | if is_unsigned { 0 } else { TAKES_SIGNED },
        number: (is_whole && !is_one).into(),
        m: lanes as u8,
        ..Op::with(run)
    })
}
