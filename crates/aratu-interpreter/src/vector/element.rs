//! Arithmetic of all lanes with one lane of another vector: done with a vector that is filled with that lane.

use super::lane::{filled, lane, mask};
use super::native::{self, Table};
use super::{index, operation};
use crate::cpu::Cpu;
use crate::op::{Op, Word, straight};

const SAME: (u32, u32) = (15, 11);
const DIFFERENT: (u32, u32) = (15, 12);
const EXTRA: (u32, u32) = (14, 11);

struct Plain {
    table: Table,
    field: (u32, u32),
    code: u32,
    is_unsigned: bool,
    size: u32,
}

fn with_lane(cpu: &mut Cpu, op: &Op) {
    let bits = 8 << op.kind;
    let all = filled(lane(cpu.v(op.m), op.shift.into(), bits), bits);
    let result = native::apply(op.number, [cpu.v(op.d), cpu.v(op.n), all, 0]);
    let kept = if op.a == 0 {
        u128::MAX
    } else {
        mask(op.a.into()).into()
    };
    cpu.set_v(op.d, result & kept);
}

pub(super) fn decode(word: Word) -> Option<Op> {
    let size = word.bits(23, 22);
    let is_float = matches!(
        (word.bits(15, 12), word.has(29)),
        (1 | 5 | 9, false) | (9, true)
    );
    let [high, middle, low] = [11, 21, 20].map(|bit| word.bits(bit, bit));
    let has_doubles = middle == 0 && (word.has(28) || word.has(30));
    let (kind, place, register) = match (is_float, size) {
        (true, 3) if has_doubles => (3, high, word.m()),
        (_, 2) => (2, high << 1 | middle, word.m()),
        (false, 1) => (1, high << 2 | middle << 1 | low, word.m() & 15),
        _ => return None,
    };
    let plain = plain_form(word)?;
    let is_one = word.has(28);
    let is_whole = if is_one { kind == 3 } else { word.has(30) };
    let as_vector = Word(
        u32::from(is_whole) << 30
            | u32::from(plain.is_unsigned) << 29
            | plain.size << 22
            | plain.code << plain.field.1,
    );
    let mut op = operation(plain.table, index(as_vector, plain.field), word);
    let is_longer = matches!(plain.table, Table::Different);
    let bits = 8 << (kind + u32::from(is_longer));
    op.a = if is_one { bits } else { 0 };
    op.m = register;
    op.kind = kind as u8;
    op.shift = place as u8;
    op.run = straight(with_lane);
    Some(op)
}

fn plain_form(word: Word) -> Option<Plain> {
    let (size, of_double) = (word.bits(23, 22), word.bits(22, 22));
    let (is_unsigned, is_one) = (word.has(29), word.has(28));
    let form = |table, field, code, is_unsigned, size| {
        Some(Plain {
            table,
            field,
            code,
            is_unsigned,
            size,
        })
    };
    let same = |code, is_unsigned, size| form(Table::Same, SAME, code, is_unsigned, size);
    let different = |code| form(Table::Different, DIFFERENT, code, is_unsigned, size);
    let extra = |code| form(Table::Extra, EXTRA, code, is_unsigned, size);
    match (word.bits(15, 12), is_unsigned) {
        (0b0001, false) => same(0b11001, false, of_double),
        (0b0101, false) => same(0b11001, false, 2 | of_double),
        (0b1001, _) => same(0b11011, !is_unsigned, of_double),
        (0b1100, false) => same(0b10110, false, size),
        (0b1101, false) => same(0b10110, true, size),
        (0b0011, false) => different(0b1001),
        (0b0111, false) => different(0b1011),
        (0b1011, false) => different(0b1101),
        (0b1101, true) => extra(0b0000),
        (0b1111, true) => extra(0b0001),
        _ if is_one => None,
        (0b0000, true) => same(0b10010, false, size),
        (0b0100, true) => same(0b10010, true, size),
        (0b1000, false) => same(0b10011, false, size),
        (0b0010, _) => different(0b1000),
        (0b0110, _) => different(0b1010),
        (0b1010, _) => different(0b1100),
        (0b1110, _) if size == 2 => extra(0b0010),
        _ => None,
    }
}
