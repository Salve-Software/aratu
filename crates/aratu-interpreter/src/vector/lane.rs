//! Lanes: read and written by their place, and copied from one vector or register to another.

use crate::cpu::{Cpu, read_from, written_to};
use crate::op::{Op, Word, straight};

pub(super) fn lane(vector: u128, index: u32, bits: u32) -> u64 {
    (vector >> (index * bits)) as u64 & mask(bits)
}

pub(super) fn with_lane(vector: u128, index: u32, bits: u32, value: u64) -> u128 {
    let place = index * bits;
    vector & !(u128::from(mask(bits)) << place) | u128::from(value & mask(bits)) << place
}

pub(super) fn filled(value: u64, bits: u32) -> u128 {
    let mut all = u128::from(value & mask(bits));
    let mut have = bits;
    while have < 128 {
        all |= all << have;
        have *= 2;
    }
    all
}

pub(super) fn mask(bits: u32) -> u64 {
    u64::MAX >> (64 - bits)
}

fn fill_with_lane(cpu: &mut Cpu, op: &Op) {
    let bits = 8 << op.kind;
    let all = filled(lane(cpu.v(op.n), op.shift.into(), bits), bits);
    cpu.set_v(op.d, all & length_mask(op));
}

fn fill_with_register(cpu: &mut Cpu, op: &Op) {
    cpu.set_v(op.d, filled(cpu.x(op.n), 8 << op.kind) & length_mask(op));
}

fn put_register(cpu: &mut Cpu, op: &Op) {
    let vector = with_lane(cpu.v(op.d), op.shift.into(), 8 << op.kind, cpu.x(op.n));
    cpu.set_v(op.d, vector);
}

fn put_lane(cpu: &mut Cpu, op: &Op) {
    let bits = 8 << op.kind;
    let value = lane(cpu.v(op.n), op.a.into(), bits);
    cpu.set_v(op.d, with_lane(cpu.v(op.d), op.shift.into(), bits, value));
}

fn take(cpu: &mut Cpu, op: &Op) {
    cpu.set(op.d, lane(cpu.v(op.n), op.shift.into(), 8 << op.kind));
}

fn take_signed<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    let bits = 8 << op.kind;
    let value = lane(cpu.v(op.n), op.shift.into(), bits) << (64 - bits);
    cpu.put::<IS_WIDE>(op.d, (value as i64 >> (64 - bits)) as u64);
}

fn length_mask(op: &Op) -> u128 {
    let is_whole = op.a == 1;
    if is_whole {
        u128::MAX
    } else {
        op.number.into()
    }
}

pub(super) fn decode(word: Word) -> Option<Op> {
    let place = word.m();
    let kind = place.trailing_zeros();
    if kind > 3 {
        return None;
    }
    let is_whole = word.has(30);
    let is_one = word.has(28);
    let mut op = Op {
        d: word.d(),
        n: word.n(),
        kind: kind as u8,
        shift: place >> (kind + 1),
        number: if is_one { mask(8 << kind) } else { u64::MAX },
        a: (is_whole && !is_one).into(),
        ..Op::new(fill_with_lane)
    };
    if is_one {
        return (word.bits(14, 11) == 0 && !word.has(29)).then_some(op);
    }
    let is_whole_register = kind == 3;
    if word.has(29) {
        op.a = (word.bits(14, 11) >> kind) as u8;
        op.run = straight(put_lane);
        return is_whole.then_some(op);
    }
    match word.bits(14, 11) {
        0b0000 | 0b0001 if is_whole_register && !is_whole => return None,
        0b0000 => {}
        0b0001 => {
            op.n = read_from(word.n());
            op.run = straight(fill_with_register);
        }
        0b0011 if is_whole => {
            op.n = read_from(word.n());
            op.run = straight(put_register);
        }
        0b0101 if kind < if is_whole { 3 } else { 2 } => {
            op.d = written_to(word.d());
            op.run = if is_whole {
                straight(take_signed::<true>)
            } else {
                straight(take_signed::<false>)
            };
        }
        0b0111 if is_whole == is_whole_register => {
            op.d = written_to(word.d());
            op.run = straight(take);
        }
        _ => return None,
    }
    Some(op)
}
