//! Instructions on a register and a number that is in them.

use super::bits;
use crate::bridge::sum;
use crate::cpu::{Cpu, read_from, written_to};
use crate::decode::Here;
use crate::op::{Op, Word, straight};

fn set(cpu: &mut Cpu, op: &Op) {
    cpu.set(op.d, op.number);
}

fn set_part<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.n) & !(0xffff << op.shift) | op.number);
}

fn add<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.n).wrapping_add(op.number));
}

fn add_with_flags<const IS_WIDE: bool, const IS_LESS: bool>(cpu: &mut Cpu, op: &Op) {
    let (value, flags) = sum::<IS_WIDE>(cpu.x(op.n), op.number, IS_LESS);
    cpu.set(op.d, value);
    cpu.flags = flags;
}

fn and(cpu: &mut Cpu, op: &Op) {
    cpu.set(op.d, cpu.x(op.n) & op.number);
}

fn and_with_flags<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    let value = cpu.x(op.n) & op.number;
    cpu.set(op.d, value);
    cpu.flags = sum::<IS_WIDE>(value, 0, false).1;
}

fn or<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.n) | op.number);
}

fn exclusive_or<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.n) ^ op.number);
}

pub(crate) fn decode(word: Word, here: Here) -> Option<Op> {
    match word.bits(25, 23) {
        0b000 | 0b001 => address(word, here),
        0b010 => Some(add_or_subtract(word)),
        0b100 => logic(word),
        0b101 => move_wide(word),
        0b110 => bits::field(word),
        0b111 => bits::extract(word),
        _ => None,
    }
}

pub(crate) fn constant(register: u8, value: u64) -> Op {
    Op {
        d: register,
        number: value,
        ..Op::new(set)
    }
}

// Without a reference a function has the place of its own instructions, for its tables of jumps, and the pages of the
// program that this is from.
fn address(word: Word, here: Here) -> Option<Op> {
    const PAGE: u64 = 0xfff;
    let (is_page, away, rest) = (word.has(31), word.signed(23, 5), word.bits(30, 29));
    let is_inside = !is_page && rest == 0 && here.has(away);
    let address = match here.at {
        _ if is_inside || here.leads_away => here.address().wrapping_add_signed(4 * away),
        Some(at) if is_page => {
            (at & !PAGE).wrapping_add_signed((away << 2 | i64::from(rest)) << 12)
        }
        _ => return None,
    };
    Some(constant(written_to(word.d()), address))
}

fn add_or_subtract(word: Word) -> Op {
    let shift = if word.has(22) { 12 } else { 0 };
    let value = u64::from(word.bits(21, 10)) << shift;
    let (is_less, has_flags) = (word.has(30), word.has(29));
    let run = match (has_flags, is_less) {
        (false, _) => word.of_width(add::<true>, add::<false>),
        (true, false) => word.of_width(
            add_with_flags::<true, false>,
            add_with_flags::<false, false>,
        ),
        (true, true) => word.of_width(add_with_flags::<true, true>, add_with_flags::<false, true>),
    };
    let number = match (has_flags, is_less) {
        (_, false) => value,
        (false, true) => value.wrapping_neg(),
        (true, true) => !value,
    };
    Op {
        d: if has_flags {
            written_to(word.d())
        } else {
            word.d()
        },
        n: word.n(),
        number,
        ..Op::with(run)
    }
}

fn logic(word: Word) -> Option<Op> {
    let run = match word.bits(30, 29) {
        0 => straight(and),
        1 => word.of_width(or::<true>, or::<false>),
        2 => word.of_width(exclusive_or::<true>, exclusive_or::<false>),
        _ => word.of_width(and_with_flags::<true>, and_with_flags::<false>),
    };
    let has_flags = word.bits(30, 29) == 3;
    Some(Op {
        d: if has_flags {
            written_to(word.d())
        } else {
            word.d()
        },
        n: read_from(word.n()),
        number: bits::mask(word)?,
        ..Op::with(run)
    })
}

fn move_wide(word: Word) -> Option<Op> {
    let shift = 16 * word.bits(22, 21);
    if shift >= word.by_width(64, 32) {
        return None;
    }
    let value = u64::from(word.bits(20, 5)) << shift;
    let d = written_to(word.d());
    match word.bits(30, 29) {
        0 => {
            let value = !value & word.by_width(u64::MAX, u32::MAX.into());
            Some(constant(d, value))
        }
        2 => Some(constant(d, value)),
        3 => Some(Op {
            d,
            n: read_from(word.d()),
            number: value,
            shift: shift as u8,
            ..Op::with(word.of_width(set_part::<true>, set_part::<false>))
        }),
        _ => None,
    }
}
