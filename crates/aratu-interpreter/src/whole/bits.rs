//! Parts of a register: taken out, put in, and the masks that stand for them.

use crate::cpu::{Cpu, read_from, written_to};
use crate::op::{Op, Word, straight};

fn take(cpu: &mut Cpu, op: &Op) {
    cpu.set(op.d, cpu.x(op.n) >> op.shift & op.number);
}

fn place(cpu: &mut Cpu, op: &Op) {
    cpu.set(op.d, (cpu.x(op.n) & op.number) << op.shift);
}

fn take_signed<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    let above = (cpu.x(op.n) << op.kind) as i64;
    cpu.put::<IS_WIDE>(op.d, (above >> op.shift) as u64);
}

fn place_signed<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    let value = (cpu.x(op.n) << op.kind) as i64 >> op.kind;
    cpu.put::<IS_WIDE>(op.d, (value as u64) << op.shift);
}

fn insert_taken<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    let part = cpu.x(op.n) >> op.shift & op.number;
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.m) & !op.number | part);
}

fn insert_placed<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    let part = (cpu.x(op.n) & op.number) << op.shift;
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.m) & !(op.number << op.shift) | part);
}

fn extract_from_two(cpu: &mut Cpu, op: &Op) {
    let both = u128::from(cpu.x(op.n)) << 64 | u128::from(cpu.x(op.m));
    cpu.set(op.d, (both >> op.shift) as u64);
}

fn extract_from_two_halves(cpu: &mut Cpu, op: &Op) {
    let both = cpu.x(op.n) << 32 | cpu.x(op.m) & 0xffff_ffff;
    cpu.put::<false>(op.d, both >> op.shift);
}

pub(super) fn field(word: Word) -> Option<Op> {
    let size = word.by_width(64, 32);
    let (turn, last) = (word.bits(21, 16), word.bits(15, 10));
    if turn >= size || last >= size || word.has(22) != word.has(31) {
        return None;
    }
    let is_taken = last >= turn;
    let (count, shift) = if is_taken {
        (last - turn + 1, turn)
    } else {
        (last + 1, size - turn)
    };
    let mut op = Op {
        d: written_to(word.d()),
        n: read_from(word.n()),
        m: read_from(word.d()),
        number: ones(count),
        shift: shift as u8,
        ..Op::new(take)
    };
    op.run = match (word.bits(30, 29), is_taken) {
        (0, true) => {
            op.kind = (63 - last) as u8;
            op.shift = (64 - count) as u8;
            word.of_width(take_signed::<true>, take_signed::<false>)
        }
        (0, false) => {
            op.kind = (64 - count) as u8;
            word.of_width(place_signed::<true>, place_signed::<false>)
        }
        (1, true) => word.of_width(insert_taken::<true>, insert_taken::<false>),
        (1, false) => word.of_width(insert_placed::<true>, insert_placed::<false>),
        (2, true) => straight(take),
        (2, false) => straight(place),
        _ => return None,
    };
    Some(op)
}

pub(super) fn extract(word: Word) -> Option<Op> {
    let is_wide = word.has(31);
    let is_right = word.bits(30, 29) == 0 && word.has(22) == is_wide && !word.has(21);
    let is_inside = is_wide || !word.has(15);
    (is_right && is_inside).then(|| Op {
        d: written_to(word.d()),
        n: read_from(word.n()),
        m: read_from(word.m()),
        shift: word.bits(15, 10) as u8,
        ..Op::with(word.of_width(extract_from_two, extract_from_two_halves))
    })
}

pub(super) fn mask(word: Word) -> Option<u64> {
    let (n, turn, last) = (word.bits(22, 22), word.bits(21, 16), word.bits(15, 10));
    let length = (n << 6 | !last & 0x3f).checked_ilog2()?;
    let size = 1 << length;
    if length == 0 || size > word.by_width(64, 32) {
        return None;
    }
    let (last, turn) = (last & (size - 1), turn & (size - 1));
    let run = ones(last + 1);
    let mut mask = run >> turn;
    if turn > 0 {
        mask |= run << (size - turn) & ones(size);
    }
    let mut filled = size;
    while filled < 64 {
        mask |= mask << filled;
        filled *= 2;
    }
    Some(mask & word.by_width(u64::MAX, u32::MAX.into()))
}

fn ones(count: u32) -> u64 {
    u64::MAX >> (64 - count)
}
