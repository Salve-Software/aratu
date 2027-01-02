//! Constants that are in an instruction in eight bits, and stand for a whole vector.

use crate::cpu::Cpu;
use crate::op::{Op, Run, Word, straight};

fn set(cpu: &mut Cpu, op: &Op) {
    cpu.set_v(op.d, both(op));
}

fn add_bits(cpu: &mut Cpu, op: &Op) {
    let value = cpu.v(op.d) | both(op);
    cpu.set_v(
        op.d,
        value
            & if op.kind == 0 {
                u64::MAX.into()
            } else {
                u128::MAX
            },
    );
}

fn take_bits(cpu: &mut Cpu, op: &Op) {
    let value = cpu.v(op.d) & !both(op);
    cpu.set_v(
        op.d,
        value
            & if op.kind == 0 {
                u64::MAX.into()
            } else {
                u128::MAX
            },
    );
}

fn both(op: &Op) -> u128 {
    let half = u128::from(op.number);
    if op.kind == 1 {
        half << 64 | half
    } else {
        half
    }
}

pub(super) fn decode(word: Word) -> Option<Op> {
    let eight = u64::from(word.bits(18, 16) << 5 | word.bits(9, 5));
    let (how, turns, is_whole) = (word.bits(15, 12), word.has(29), word.has(30));
    if word.has(11) {
        return None;
    }
    let (value, changes) = match how {
        0b0000..=0b0111 => {
            let value = eight << (8 * (how >> 1));
            (repeated(value, 32), how & 1 == 1)
        }
        0b1000..=0b1011 => {
            let value = eight << (8 * (how >> 1 & 1));
            (repeated(value, 16), how & 1 == 1)
        }
        0b1100 => (repeated(eight << 8 | 0xff, 32), false),
        0b1101 => (repeated(eight << 16 | 0xffff, 32), false),
        0b1110 if turns => return Some(with(word, straight(set), bytes_of_bits(eight))),
        0b1110 => return Some(with(word, straight(set), repeated(eight, 8))),
        _ if turns && !is_whole => return None,
        _ if turns => return Some(with(word, straight(set), double(eight))),
        _ => {
            return Some(with(
                word,
                straight(set),
                repeated(single(eight).into(), 32),
            ));
        }
    };
    Some(match (changes, turns) {
        (true, false) => with(word, straight(add_bits), value),
        (true, true) => with(word, straight(take_bits), value),
        (false, false) => with(word, straight(set), value),
        (false, true) => with(word, straight(set), !value),
    })
}

pub(super) fn of_float(word: Word) -> Option<Op> {
    let eight = u64::from(word.bits(20, 13));
    let number = match word.bits(23, 22) {
        0 => single(eight).into(),
        1 => double(eight),
        _ => return None,
    };
    Some(Op {
        d: word.d(),
        number,
        ..Op::new(set)
    })
}

fn with(word: Word, run: Run, value: u64) -> Op {
    Op {
        d: word.d(),
        number: value,
        kind: word.has(30).into(),
        ..Op::with(run)
    }
}

fn repeated(value: u64, bits: u32) -> u64 {
    (0..64 / bits).fold(0, |all, index| all | value << (index * bits))
}

fn bytes_of_bits(eight: u64) -> u64 {
    (0..8).fold(0, |all, bit| all | ((eight >> bit & 1) * 0xff) << (8 * bit))
}

fn single(eight: u64) -> u32 {
    let eight = eight as u32;
    let exponent = if eight >> 6 & 1 == 1 {
        0b01_1111
    } else {
        0b10_0000
    };
    (eight >> 7) << 31 | exponent << 25 | (eight & 0x3f) << 19
}

fn double(eight: u64) -> u64 {
    let exponent = if eight >> 6 & 1 == 1 {
        0b0_1111_1111
    } else {
        0b1_0000_0000
    };
    (eight >> 7) << 63 | exponent << 54 | (eight & 0x3f) << 48
}
