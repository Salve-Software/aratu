//! Vectors of half floats. A compiler changes their signs as it makes a constant, also where nobody has such floats.

use crate::cpu::Cpu;
use crate::op::{Op, Word};

const SIGNS: u128 = 0x8000_8000_8000_8000_8000_8000_8000_8000;

fn change_signs(cpu: &mut Cpu, op: &Op) {
    cpu.set_v(op.d, (cpu.v(op.n) ^ SIGNS) & length_mask(op));
}

fn remove_signs(cpu: &mut Cpu, op: &Op) {
    cpu.set_v(op.d, cpu.v(op.n) & !SIGNS & length_mask(op));
}

fn length_mask(op: &Op) -> u128 {
    u128::MAX >> op.shift
}

pub(super) fn decode(word: Word) -> Option<Op> {
    const SIGN: u32 = 0b0_1111;
    let is_of_all = word.bits(23, 22) == 0b11 && !word.has(28);
    if !is_of_all || word.bits(16, 12) != SIGN {
        return None;
    }
    let mut op = Op::new(remove_signs);
    if word.has(29) {
        op = Op::new(change_signs);
    }
    Some(Op {
        d: word.d(),
        n: word.n(),
        shift: if word.has(30) { 0 } else { 64 },
        ..op
    })
}
