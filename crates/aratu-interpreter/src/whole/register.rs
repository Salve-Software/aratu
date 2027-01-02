//! Instructions on registers alone.

use std::hint::select_unpredictable;

use crate::bridge::sum;
use crate::cpu::{Cpu, Flags, read_from, written_to};
use crate::op::{Op, Run, Word, straight};

const NO_SHIFT: u8 = 4;

fn add<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.n).wrapping_add(cpu.x(op.m)));
}

fn subtract<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.n).wrapping_sub(cpu.x(op.m)));
}

fn compare<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    let (value, flags) = sum::<IS_WIDE>(cpu.x(op.n), !cpu.x(op.m), true);
    cpu.set(op.d, value);
    cpu.flags = flags;
}

#[inline]
fn add_to<const IS_WIDE: bool, const HAS_FLAGS: bool>(
    cpu: &mut Cpu,
    op: &Op,
    with: u64,
    carry: bool,
) {
    let value = cpu.x(op.n);
    if HAS_FLAGS {
        let (value, flags) = sum::<IS_WIDE>(value, with, carry);
        cpu.set(op.d, value);
        cpu.flags = flags;
    } else {
        let value = value.wrapping_add(with).wrapping_add(carry.into());
        cpu.put::<IS_WIDE>(op.d, value);
    }
}

fn add_shifted<const IS_WIDE: bool, const KIND: u8, const HAS_FLAGS: bool>(cpu: &mut Cpu, op: &Op) {
    let with = shifted::<IS_WIDE, KIND>(cpu.x(op.m), op) ^ op.number;
    add_to::<IS_WIDE, HAS_FLAGS>(cpu, op, with, op.number != 0);
}

fn add_extended<const IS_WIDE: bool, const HAS_FLAGS: bool>(cpu: &mut Cpu, op: &Op) {
    let with = extended(cpu.x(op.m), op.kind) << op.shift ^ op.number;
    add_to::<IS_WIDE, HAS_FLAGS>(cpu, op, with, op.number != 0);
}

fn add_with_carry<const IS_WIDE: bool, const HAS_FLAGS: bool>(cpu: &mut Cpu, op: &Op) {
    let with = cpu.x(op.m) ^ op.number;
    add_to::<IS_WIDE, HAS_FLAGS>(cpu, op, with, cpu.flags.has_carry());
}

fn copy<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.m));
}

fn and<const IS_WIDE: bool, const KIND: u8>(cpu: &mut Cpu, op: &Op) {
    let with = shifted::<IS_WIDE, KIND>(cpu.x(op.m), op) ^ op.number;
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.n) & with);
}

fn and_with_flags<const IS_WIDE: bool, const KIND: u8>(cpu: &mut Cpu, op: &Op) {
    let with = shifted::<IS_WIDE, KIND>(cpu.x(op.m), op) ^ op.number;
    let value = cpu.x(op.n) & with;
    cpu.put::<IS_WIDE>(op.d, value);
    cpu.flags = sum::<IS_WIDE>(value, 0, false).1;
}

fn or<const IS_WIDE: bool, const KIND: u8>(cpu: &mut Cpu, op: &Op) {
    let with = shifted::<IS_WIDE, KIND>(cpu.x(op.m), op) ^ op.number;
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.n) | with);
}

fn exclusive_or<const IS_WIDE: bool, const KIND: u8>(cpu: &mut Cpu, op: &Op) {
    let with = shifted::<IS_WIDE, KIND>(cpu.x(op.m), op) ^ op.number;
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.n) ^ with);
}

fn select<const IS_WIDE: bool, const ADDS: bool>(cpu: &mut Cpu, op: &Op) {
    let other = (cpu.x(op.m) ^ op.number).wrapping_add(ADDS.into());
    let value = select_unpredictable(cpu.flags.hold(op.a), cpu.x(op.n), other);
    cpu.put::<IS_WIDE>(op.d, value);
}

fn compare_if<const IS_WIDE: bool, const IS_LESS: bool>(cpu: &mut Cpu, op: &Op) {
    let with = cpu.x(op.m).wrapping_add(op.number);
    cpu.flags = if !cpu.flags.hold(op.a) {
        Flags::from_bits(op.kind.into())
    } else if IS_LESS {
        sum::<IS_WIDE>(cpu.x(op.n), !with, true).1
    } else {
        sum::<IS_WIDE>(cpu.x(op.n), with, false).1
    };
}

fn multiply_add<const IS_WIDE: bool, const IS_LESS: bool>(cpu: &mut Cpu, op: &Op) {
    let product = cpu.x(op.n).wrapping_mul(cpu.x(op.m));
    let product = if IS_LESS {
        product.wrapping_neg()
    } else {
        product
    };
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.a).wrapping_add(product));
}

fn multiply_halves<const IS_SIGNED: bool, const IS_LESS: bool>(cpu: &mut Cpu, op: &Op) {
    let [n, m] = [cpu.x(op.n), cpu.x(op.m)];
    let product = if IS_SIGNED {
        (i64::from(n as i32) * i64::from(m as i32)) as u64
    } else {
        u64::from(n as u32) * u64::from(m as u32)
    };
    let product = if IS_LESS {
        product.wrapping_neg()
    } else {
        product
    };
    cpu.set(op.d, cpu.x(op.a).wrapping_add(product));
}

fn multiply_high<const IS_SIGNED: bool>(cpu: &mut Cpu, op: &Op) {
    let [n, m] = [cpu.x(op.n), cpu.x(op.m)];
    let product = if IS_SIGNED {
        (i128::from(n as i64) * i128::from(m as i64)) as u128
    } else {
        u128::from(n) * u128::from(m)
    };
    cpu.set(op.d, (product >> 64) as u64);
}

fn divide<const IS_WIDE: bool, const IS_SIGNED: bool>(cpu: &mut Cpu, op: &Op) {
    let [n, m] = [cpu.x(op.n), cpu.x(op.m)].map(cpu_width::<IS_WIDE>);
    let value = match (IS_SIGNED, IS_WIDE) {
        _ if m == 0 => 0,
        (false, _) => n / m,
        (true, true) => (n as i64).wrapping_div(m as i64) as u64,
        (true, false) => (n as i32).wrapping_div(m as i32) as u64,
    };
    cpu.put::<IS_WIDE>(op.d, value);
}

fn shift_left<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    let by = cpu.x(op.m) % if IS_WIDE { 64 } else { 32 };
    cpu.put::<IS_WIDE>(op.d, cpu.x(op.n) << by);
}

fn shift_right<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    let by = cpu.x(op.m) % if IS_WIDE { 64 } else { 32 };
    cpu.set(op.d, cpu_width::<IS_WIDE>(cpu.x(op.n)) >> by);
}

fn shift_right_signed<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    let by = cpu.x(op.m) % if IS_WIDE { 64 } else { 32 };
    let value = if IS_WIDE {
        cpu.x(op.n) as i64
    } else {
        i64::from(cpu.x(op.n) as i32)
    };
    cpu.put::<IS_WIDE>(op.d, (value >> by) as u64);
}

fn turn_right<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    let by = cpu.x(op.m) as u32;
    let value = cpu.x(op.n);
    let turned = if IS_WIDE {
        value.rotate_right(by % 64)
    } else {
        (value as u32).rotate_right(by % 32).into()
    };
    cpu.set(op.d, turned);
}

fn checksum(cpu: &mut Cpu, op: &Op) {
    cpu.set(
        op.d,
        checksum_of(cpu.x(op.n) as u32, cpu.x(op.m), op).into(),
    );
}

fn reverse_bits<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    cpu.set(
        op.d,
        cpu.x(op.n).reverse_bits() >> if IS_WIDE { 0 } else { 32 },
    );
}

fn reverse_bytes<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    cpu.set(
        op.d,
        cpu.x(op.n).swap_bytes() >> if IS_WIDE { 0 } else { 32 },
    );
}

fn reverse_bytes_of_halves(cpu: &mut Cpu, op: &Op) {
    cpu.set(op.d, cpu.x(op.n).swap_bytes().rotate_left(32));
}

fn swap_neighbors<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    const EVEN: u64 = 0x00ff_00ff_00ff_00ff;
    let value = cpu.x(op.n);
    cpu.put::<IS_WIDE>(op.d, value >> 8 & EVEN | (value & EVEN) << 8);
}

fn leading_zeros<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    let value = cpu_width::<IS_WIDE>(cpu.x(op.n));
    cpu.set(
        op.d,
        u64::from(value.leading_zeros()) - if IS_WIDE { 0 } else { 32 },
    );
}

fn leading_signs<const IS_WIDE: bool>(cpu: &mut Cpu, op: &Op) {
    let value = if IS_WIDE {
        cpu.x(op.n) as i64
    } else {
        i64::from(cpu.x(op.n) as i32)
    };
    let zeros = (value ^ value >> 63).leading_zeros();
    cpu.set(op.d, u64::from(zeros) - if IS_WIDE { 1 } else { 33 });
}

pub(crate) fn decode(word: Word) -> Option<Op> {
    let mut op = Op {
        d: written_to(word.d()),
        n: read_from(word.n()),
        m: read_from(word.m()),
        a: read_from(word.a()),
        ..Op::new(copy::<true>)
    };
    let is_less = word.has(30);
    if !word.has(28) {
        let is_shift_too_long = !word.has(31) && word.has(15);
        return match (word.has(24), word.has(21)) {
            (true, true) => extended_addition(word, op),
            _ if is_shift_too_long => None,
            (true, false) if word.bits(23, 22) == 3 => None,
            (true, false) => Some(addition(word, op)),
            (false, _) => Some(logic(word, op)),
        };
    }
    if word.has(24) {
        op.run = product(word)?;
        return Some(op);
    }
    op.run = match word.bits(23, 21) {
        0b000 if word.bits(15, 10) == 0 => {
            op.number = if is_less { u64::MAX } else { 0 };
            if word.has(29) {
                word.of_width(add_with_carry::<true, true>, add_with_carry::<false, true>)
            } else {
                word.of_width(
                    add_with_carry::<true, false>,
                    add_with_carry::<false, false>,
                )
            }
        }
        0b010 if word.has(29) && !word.has(10) && !word.has(4) => {
            return Some(condition(word, op));
        }
        0b100 if !word.has(29) && !word.has(11) => {
            op.a = word.bits(15, 12) as u8;
            op.number = if is_less { u64::MAX } else { 0 };
            if word.has(10) {
                word.of_width(select::<true, true>, select::<false, true>)
            } else {
                word.of_width(select::<true, false>, select::<false, false>)
            }
        }
        0b110 if is_less => of_one_register(word)?,
        0b110 => of_two_registers(word, &mut op)?,
        _ => return None,
    };
    Some(op)
}

macro_rules! by_kind {
    ($word:expr, $does:ident $(, $more:literal)?) => {
        match $word.bits(23, 22) {
            _ if $word.bits(15, 10) == 0 => {
                $word.of_width($does::<true, NO_SHIFT $(, $more)?>, $does::<false, NO_SHIFT $(, $more)?>)
            }
            0 => $word.of_width($does::<true, 0 $(, $more)?>, $does::<false, 0 $(, $more)?>),
            1 => $word.of_width($does::<true, 1 $(, $more)?>, $does::<false, 1 $(, $more)?>),
            2 => $word.of_width($does::<true, 2 $(, $more)?>, $does::<false, 2 $(, $more)?>),
            _ => $word.of_width($does::<true, 3 $(, $more)?>, $does::<false, 3 $(, $more)?>),
        }
    };
}

fn logic(word: Word, mut op: Op) -> Op {
    let kind = word.bits(30, 29);
    let is_copy = word.n() == 31 && word.bits(15, 10) == 0 && !word.has(21);
    op.shift = word.bits(15, 10) as u8;
    op.number = if word.has(21) { u64::MAX } else { 0 };
    op.run = match kind {
        1 if is_copy => word.of_width(copy::<true>, copy::<false>),
        0 => by_kind!(word, and),
        1 => by_kind!(word, or),
        2 => by_kind!(word, exclusive_or),
        _ => by_kind!(word, and_with_flags),
    };
    op
}

fn extended_addition(word: Word, mut op: Op) -> Option<Op> {
    const LONGEST_SHIFT: u32 = 4;
    let has_flags = word.has(29);
    op.number = if word.has(30) { u64::MAX } else { 0 };
    op.n = word.n();
    if !has_flags {
        op.d = word.d();
    }
    op.kind = word.bits(15, 13) as u8;
    op.shift = word.bits(12, 10) as u8;
    op.run = if has_flags {
        word.of_width(add_extended::<true, true>, add_extended::<false, true>)
    } else {
        word.of_width(add_extended::<true, false>, add_extended::<false, false>)
    };
    let is_right = word.bits(23, 22) == 0 && word.bits(12, 10) <= LONGEST_SHIFT;
    is_right.then_some(op)
}

fn addition(word: Word, mut op: Op) -> Op {
    let (is_less, has_flags) = (word.has(30), word.has(29));
    op.number = if is_less { u64::MAX } else { 0 };
    op.shift = word.bits(15, 10) as u8;
    op.run = match (op.shift, is_less, has_flags) {
        (0, false, false) => word.of_width(add::<true>, add::<false>),
        (0, true, false) => word.of_width(subtract::<true>, subtract::<false>),
        (0, true, true) => word.of_width(compare::<true>, compare::<false>),
        (_, _, true) => by_kind!(word, add_shifted, true),
        (_, _, false) => by_kind!(word, add_shifted, false),
    };
    op
}

fn product(word: Word) -> Option<Run> {
    Some(match (word.bits(23, 21), word.has(15)) {
        (0, false) => word.of_width(multiply_add::<true, false>, multiply_add::<false, false>),
        (0, true) => word.of_width(multiply_add::<true, true>, multiply_add::<false, true>),
        (1, false) => straight(multiply_halves::<true, false>),
        (1, true) => straight(multiply_halves::<true, true>),
        (2, false) => straight(multiply_high::<true>),
        (5, false) => straight(multiply_halves::<false, false>),
        (5, true) => straight(multiply_halves::<false, true>),
        (6, false) => straight(multiply_high::<false>),
        _ => return None,
    })
}

fn condition(word: Word, mut op: Op) -> Op {
    op.a = word.bits(15, 12) as u8;
    op.kind = word.bits(3, 0) as u8;
    if word.has(11) {
        op.number = u64::from(word.m());
        op.m = read_from(31);
    }
    op.run = if word.has(30) {
        word.of_width(compare_if::<true, true>, compare_if::<false, true>)
    } else {
        word.of_width(compare_if::<true, false>, compare_if::<false, false>)
    };
    op
}

fn of_two_registers(word: Word, op: &mut Op) -> Option<Run> {
    Some(match word.bits(15, 10) {
        2 => word.of_width(divide::<true, false>, divide::<false, false>),
        3 => word.of_width(divide::<true, true>, divide::<false, true>),
        8 => word.of_width(shift_left::<true>, shift_left::<false>),
        9 => word.of_width(shift_right::<true>, shift_right::<false>),
        10 => word.of_width(shift_right_signed::<true>, shift_right_signed::<false>),
        11 => word.of_width(turn_right::<true>, turn_right::<false>),
        16..=23 => {
            op.kind = word.bits(11, 10) as u8;
            op.number = if word.has(12) {
                0x82f6_3b78
            } else {
                0xedb8_8320
            };
            straight(checksum)
        }
        _ => return None,
    })
}

fn of_one_register(word: Word) -> Option<Run> {
    if word.m() != 0 {
        return None;
    }
    Some(match word.bits(15, 10) {
        0 => word.of_width(reverse_bits::<true>, reverse_bits::<false>),
        1 => word.of_width(swap_neighbors::<true>, swap_neighbors::<false>),
        2 => word.of_width(reverse_bytes_of_halves, reverse_bytes::<false>),
        3 => straight(reverse_bytes::<true>),
        4 => word.of_width(leading_zeros::<true>, leading_zeros::<false>),
        5 => word.of_width(leading_signs::<true>, leading_signs::<false>),
        _ => return None,
    })
}

#[inline]
fn cpu_width<const IS_WIDE: bool>(value: u64) -> u64 {
    if IS_WIDE { value } else { value & 0xffff_ffff }
}

#[inline]
fn shifted<const IS_WIDE: bool, const KIND: u8>(value: u64, op: &Op) -> u64 {
    let by = u32::from(op.shift);
    if KIND == NO_SHIFT {
        return value;
    }
    if IS_WIDE {
        return match KIND {
            0 => value << by,
            1 => value >> by,
            2 => (value as i64 >> by) as u64,
            _ => value.rotate_right(by),
        };
    }
    let value = value as u32;
    u64::from(match KIND {
        0 => value << by,
        1 => value >> by,
        2 => (value as i32 >> by) as u32,
        _ => value.rotate_right(by),
    })
}

pub(crate) fn is_whole(kind: u8) -> bool {
    kind % 4 == 3
}

#[inline]
pub(crate) fn extended(value: u64, kind: u8) -> u64 {
    match kind {
        0 => value & 0xff,
        1 => value & 0xffff,
        2 => value & 0xffff_ffff,
        4 => value as i8 as u64,
        5 => value as i16 as u64,
        6 => value as i32 as u64,
        _ => value,
    }
}

fn checksum_of(sum: u32, data: u64, op: &Op) -> u32 {
    let polynomial = op.number as u32;
    let bytes = data.to_le_bytes();
    bytes[..1 << op.kind].iter().fold(sum, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            sum >> 1 ^ if sum & 1 == 1 { polynomial } else { 0 }
        })
    })
}
