//! Single floats: arithmetic, comparisons, choices, and the way to whole numbers and back.

use super::native::{self, Table};
use super::{constant, fixed, operation};
use crate::cpu::{Cpu, Flags, read_from, written_to};
use crate::op::{Op, Word, straight};

const HALF: u32 = 3;
const TO_WHOLE_AS_JAVASCRIPT: u32 = 0b011_1110;

fn compare(cpu: &mut Cpu, op: &Op) {
    cpu.flags = native::compare(op.number, [cpu.v(op.n), cpu.v(op.m)]);
}

fn compare_if(cpu: &mut Cpu, op: &Op) {
    if cpu.flags.hold(op.a) {
        compare(cpu, op);
    } else {
        cpu.flags = Flags::from_bits(op.kind.into());
    }
}

fn select(cpu: &mut Cpu, op: &Op) {
    let from = if cpu.flags.hold(op.a) { op.n } else { op.m };
    cpu.set_v(op.d, cpu.v(from) & u128::from(op.number));
}

fn to_whole(cpu: &mut Cpu, op: &Op) {
    cpu.set(op.d, native::to_whole(op.number, cpu.v(op.n)));
}

fn from_whole(cpu: &mut Cpu, op: &Op) {
    cpu.set_v(
        op.d,
        native::from_whole(op.number, cpu.v(op.d), cpu.x(op.n)),
    );
}

pub(super) fn decode(word: Word) -> Option<Op> {
    if word.has(29) {
        return None;
    }
    let kind = word.bits(23, 22);
    if word.has(24) {
        let index = kind << 2 | word.bits(21, 21) << 1 | word.bits(15, 15);
        return (!word.has(31)).then(|| operation(Table::FloatThree, index, word));
    }
    if !word.has(21) {
        return fixed::decode(word);
    }
    match word.bits(11, 10) {
        0b00 if word.bits(15, 12) == 0 => convert(word),
        _ if word.has(31) => None,
        0b00 if word.bits(14, 12) == 0b100 => {
            let index = kind << 6 | word.bits(20, 15);
            Some(operation(Table::FloatAlone, index, word))
        }
        0b00 if word.bits(15, 12) == 0b0010 && word.bits(2, 0) == 0 => {
            Some(comparison(word, word.bits(4, 3)))
        }
        0b00 if word.has(12) && word.n() == 0 => constant::of_float(word),
        0b01 => {
            let mut op = comparison(word, word.bits(4, 4) << 1);
            op.run = straight(compare_if);
            op.a = word.bits(15, 12) as u8;
            op.kind = word.bits(3, 0) as u8;
            Some(op)
        }
        0b10 => Some(operation(
            Table::FloatPair,
            kind << 4 | word.bits(15, 12),
            word,
        )),
        0b11 => Some(Op {
            d: word.d(),
            n: word.n(),
            m: word.m(),
            a: word.bits(15, 12) as u8,
            number: match kind {
                0 => u32::MAX.into(),
                1 => u64::MAX,
                HALF => u16::MAX.into(),
                _ => return None,
            },
            ..Op::new(select)
        }),
        _ => None,
    }
}

fn comparison(word: Word, how: u32) -> Op {
    let mut op = operation(Table::FloatCompare, word.bits(23, 22) << 2 | how, word);
    op.run = straight(compare);
    op
}

fn convert(word: Word) -> Option<Op> {
    let how = word.bits(23, 22) << 5 | word.bits(20, 16);
    if how == TO_WHOLE_AS_JAVASCRIPT {
        return None;
    }
    let index = word.bits(31, 31) << 7 | how;
    let mut op = operation(Table::Convert, index, word);
    if matches!(word.bits(18, 16), 2 | 3 | 7) {
        op.n = read_from(word.n());
        op.run = straight(from_whole);
    } else {
        op.d = written_to(word.d());
        op.run = straight(to_whole);
    }
    Some(op)
}
