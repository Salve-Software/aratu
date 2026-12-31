//! Two registers that are loaded or stored at once.

use super::{AFTER, BEFORE, Part, Value, place, read, write};
use crate::cpu::{Cpu, read_from, written_to};
use crate::op::{Op, Run, Word, straight};

fn load<T: Value, const IS_NEAR: bool>(cpu: &mut Cpu, op: &Op) {
    let at = place::<IS_NEAR>(cpu, op);
    let [first, second] = read::<[T; 2]>(at);
    cpu.set(op.d, first.widen());
    cpu.set(op.m, second.widen());
}

fn store<T: Value, const IS_NEAR: bool>(cpu: &mut Cpu, op: &Op) {
    let both = [cpu.x(op.d), cpu.x(op.m)].map(T::narrow);
    write(place::<IS_NEAR>(cpu, op), both);
}

fn load_vectors<T: Part, const IS_NEAR: bool>(cpu: &mut Cpu, op: &Op) {
    let at = place::<IS_NEAR>(cpu, op);
    let [first, second] = read::<[T; 2]>(at);
    cpu.set_v(op.d, first.widen());
    cpu.set_v(op.m, second.widen());
}

fn store_vectors<T: Part, const IS_NEAR: bool>(cpu: &mut Cpu, op: &Op) {
    let both = [cpu.v(op.d), cpu.v(op.m)].map(T::narrow);
    write(place::<IS_NEAR>(cpu, op), both);
}

pub(super) fn decode(word: Word) -> Option<Op> {
    let (is_vector, is_load) = (word.has(26), word.has(22));
    let what = word.bits(31, 30);
    let scale = if is_vector { 2 + what } else { 2 + (what >> 1) };
    let name = |register| match (is_vector, is_load) {
        (true, _) => register,
        (false, true) => written_to(register),
        (false, false) => read_from(register),
    };
    let mode = word.bits(24, 23);
    let run = if mode & 1 == 0 {
        access::<true>(word)?
    } else {
        access::<false>(word)?
    };
    Some(Op {
        d: name(word.d()),
        n: word.n(),
        m: name(word.a()),
        number: (word.signed(21, 15) << scale) as u64,
        kind: if mode == 1 { AFTER } else { BEFORE },
        ..Op::with(run)
    })
}

fn access<const IS_NEAR: bool>(word: Word) -> Option<Run> {
    let is_load = word.has(22);
    let choose = |loads: Run, stores: Run| Some(if is_load { loads } else { stores });
    match (word.has(26), word.bits(31, 30)) {
        (false, 0) => choose(
            straight(load::<u32, IS_NEAR>),
            straight(store::<u32, IS_NEAR>),
        ),
        (false, 1) if is_load => Some(straight(load::<i32, IS_NEAR>)),
        (false, 2) => choose(
            straight(load::<u64, IS_NEAR>),
            straight(store::<u64, IS_NEAR>),
        ),
        (true, 0) => choose(
            straight(load_vectors::<u32, IS_NEAR>),
            straight(store_vectors::<u32, IS_NEAR>),
        ),
        (true, 1) => choose(
            straight(load_vectors::<u64, IS_NEAR>),
            straight(store_vectors::<u64, IS_NEAR>),
        ),
        (true, 2) => choose(
            straight(load_vectors::<u128, IS_NEAR>),
            straight(store_vectors::<u128, IS_NEAR>),
        ),
        _ => None,
    }
}
