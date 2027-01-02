//! Loads and stores of vectors that go through their lanes: `ld1` to `ld4` and `st1` to `st4`.

use super::{read, write};
use crate::cpu::{Cpu, read_from};
use crate::op::{Op, Word, and_back};

const WHOLE: usize = 16;
const POST_BY_LENGTH: u8 = 31;

#[derive(Clone, Copy)]
struct Shape {
    registers: u8,
    together: u8,
}

fn each_lane(cpu: &mut Cpu, op: &Op) {
    let word = Word(op.number as u32);
    let shape = shape_of(word.bits(15, 12)).expect("it was looked at as the function was read");
    let bytes = 1 << word.bits(11, 10);
    let length = if word.has(30) { WHOLE } else { WHOLE / 2 };
    let (base, is_load) = (cpu.x(op.n), word.has(22));
    let mut at = base;
    for group in 0..shape.registers / shape.together {
        let first = op.d + group;
        for place in (0..length).step_by(bytes) {
            for register in 0..shape.together {
                move_lane(cpu, first + register, (place, bytes), at, is_load);
                at += bytes as u64;
            }
        }
        if is_load {
            (0..shape.together).for_each(|register| keep(cpu, first + register, length));
        }
    }
    move_on(cpu, op, word, at - base);
}

fn one_lane(cpu: &mut Cpu, op: &Op) {
    let word = Word(op.number as u32);
    let (scale, index) = lane_of(word);
    let bytes = 1 << scale;
    let base = cpu.x(op.n);
    for register in 0..together(word) {
        let at = base + u64::from(register) * bytes as u64;
        move_lane(
            cpu,
            op.d + register,
            (index as usize * bytes, bytes),
            at,
            word.has(22),
        );
    }
    move_on(cpu, op, word, u64::from(together(word)) * bytes as u64);
}

fn all_lanes(cpu: &mut Cpu, op: &Op) {
    let word = Word(op.number as u32);
    let bytes = 1 << word.bits(11, 10);
    let length = if word.has(30) { WHOLE } else { WHOLE / 2 };
    let base = cpu.x(op.n);
    for register in 0..together(word) {
        let at = base + u64::from(register) * bytes as u64;
        for place in (0..length).step_by(bytes) {
            move_lane(cpu, op.d + register, (place, bytes), at, true);
        }
        keep(cpu, op.d + register, length);
    }
    move_on(cpu, op, word, u64::from(together(word)) * bytes as u64);
}

pub(super) fn decode(word: Word) -> Option<Op> {
    let mut op = Op {
        d: word.d(),
        n: word.n(),
        m: read_from(word.m()),
        number: word.0.into(),
        ..Op::with(and_back(each_lane))
    };
    let moves_on = word.has(23);
    if !moves_on && word.m() != 0 {
        return None;
    }
    if !word.has(24) {
        shape_of(word.bits(15, 12))?;
        return (!word.has(21)).then_some(op);
    }
    op.run = if word.bits(15, 14) == 3 {
        and_back(all_lanes)
    } else {
        and_back(one_lane)
    };
    Some(op)
}

fn shape_of(kind: u32) -> Option<Shape> {
    let (registers, together) = match kind {
        0b0000 => (4, 4),
        0b0010 => (4, 1),
        0b0100 => (3, 3),
        0b0110 => (3, 1),
        0b0111 => (1, 1),
        0b1000 => (2, 2),
        0b1010 => (2, 1),
        _ => return None,
    };
    Some(Shape {
        registers,
        together,
    })
}

fn together(word: Word) -> u8 {
    (word.bits(13, 13) << 1 | word.bits(21, 21)) as u8 + 1
}

fn lane_of(word: Word) -> (u32, u32) {
    let index = word.bits(30, 30) << 3 | word.bits(12, 10);
    match word.bits(15, 14) {
        0 => (0, index),
        1 => (1, index >> 1),
        _ if word.has(10) => (3, index >> 3),
        _ => (2, index >> 2),
    }
}

fn move_lane(cpu: &mut Cpu, register: u8, (place, bytes): (usize, usize), at: u64, is_load: bool) {
    let mut all = cpu.v(register).to_le_bytes();
    let lane = &mut all[place..place + bytes];
    for (away, byte) in (0..).zip(lane) {
        if is_load {
            *byte = read(at + away);
        } else {
            write(at + away, *byte);
        }
    }
    if is_load {
        cpu.set_v(register, u128::from_le_bytes(all));
    }
}

fn keep(cpu: &mut Cpu, register: u8, length: usize) {
    if length < WHOLE {
        cpu.set_v(register, cpu.v(register) & u128::from(u64::MAX));
    }
}

fn move_on(cpu: &mut Cpu, op: &Op, word: Word, length: u64) {
    if word.has(23) {
        let by = if word.m() == POST_BY_LENGTH {
            length
        } else {
            cpu.x(op.m)
        };
        cpu.set(op.n, cpu.x(op.n).wrapping_add(by));
    }
}
