//! Bytes that are looked up in other vectors, and bytes taken from the middle of two.

use crate::cpu::Cpu;
use crate::op::{Op, Word, straight};

fn look_up<const KEEPS: bool>(cpu: &mut Cpu, op: &Op) {
    let bytes: Vec<u8> = (0..op.a)
        .flat_map(|next| cpu.v(op.n + next).to_le_bytes())
        .collect();
    let (wanted, old) = (cpu.v(op.m).to_le_bytes(), cpu.v(op.d).to_le_bytes());
    let mut found = [0; 16];
    for (place, byte) in found.iter_mut().enumerate().take(op.shift.into()) {
        let other = if KEEPS { old[place] } else { 0 };
        *byte = bytes
            .get(usize::from(wanted[place]))
            .copied()
            .unwrap_or(other);
    }
    cpu.set_v(op.d, u128::from_le_bytes(found));
}

fn take_from_two(cpu: &mut Cpu, op: &Op) {
    let by = 8 * u32::from(op.shift);
    let [low, high] = [cpu.v(op.n), cpu.v(op.m)];
    let taken = if by == 0 {
        low
    } else {
        low >> by | high << (128 - by)
    };
    cpu.set_v(op.d, taken);
}

fn take_from_two_halves(cpu: &mut Cpu, op: &Op) {
    let half = u128::from(u64::MAX);
    let both = cpu.v(op.n) & half | cpu.v(op.m) << 64;
    cpu.set_v(op.d, both >> (8 * u32::from(op.shift)) & half);
}

pub(super) fn decode(word: Word) -> Option<Op> {
    let is_whole = word.has(30);
    let mut op = Op {
        d: word.d(),
        n: word.n(),
        m: word.m(),
        ..Op::new(take_from_two)
    };
    if word.has(29) {
        op.shift = word.bits(14, 11) as u8;
        if !is_whole {
            op.run = straight(take_from_two_halves);
        }
        return (!word.has(10) && (is_whole || op.shift < 8)).then_some(op);
    }
    if word.bits(11, 10) != 0 {
        return None;
    }
    op.a = word.bits(14, 13) as u8 + 1;
    op.shift = if is_whole { 16 } else { 8 };
    op.run = if word.has(12) {
        straight(look_up::<true>)
    } else {
        straight(look_up::<false>)
    };
    Some(op)
}
