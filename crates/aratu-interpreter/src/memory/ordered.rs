//! Loads and stores that other threads see in order, and those that look whether another came between.

use std::sync::atomic::Ordering::SeqCst;
use std::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, AtomicU64, fence};

use super::{Half, Value, read, write};
use crate::cpu::{Cpu, read_from, written_to};
use crate::op::{Op, Run, Word, straight};

// A store that looks for others is made if the value is there that the load before it read.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Watched {
    at: Option<u64>,
    value: u64,
}

pub(super) trait Shared: Value {
    fn exchange(at: u64, old: u64, new: u64) -> bool;
}

macro_rules! shared {
    ($($kind:ty as $atomic:ty),+) => {$(
        impl Shared for $kind {
            fn exchange(at: u64, old: u64, new: u64) -> bool {
                // SAFETY: a program is loaded for code that is right to share a value here.
                let shared = unsafe { <$atomic>::from_ptr(at as *mut $kind) };
                shared.compare_exchange(old as $kind, new as $kind, SeqCst, SeqCst).is_ok()
            }
        }
    )+};
}

shared!(
    u8 as AtomicU8,
    u16 as AtomicU16,
    u32 as AtomicU32,
    u64 as AtomicU64
);

fn load<T: Value>(cpu: &mut Cpu, op: &Op) {
    let value = read::<T>(cpu.x(op.n).wrapping_add(op.number));
    fence(SeqCst);
    cpu.set(op.d, value.widen());
}

fn store<T: Value>(cpu: &mut Cpu, op: &Op) {
    fence(SeqCst);
    write(cpu.x(op.n).wrapping_add(op.number), T::narrow(cpu.x(op.d)));
    fence(SeqCst);
}

fn load_watching<T: Shared>(cpu: &mut Cpu, op: &Op) {
    let at = cpu.x(op.n);
    let value = read::<T>(at).widen();
    fence(SeqCst);
    cpu.watched = Watched {
        at: Some(at),
        value,
    };
    cpu.set(op.d, value);
}

fn store_if_watched<T: Shared>(cpu: &mut Cpu, op: &Op) {
    let at = cpu.x(op.n);
    let watched = std::mem::take(&mut cpu.watched);
    let is_there = watched.at == Some(at) && T::exchange(at, watched.value, cpu.x(op.d));
    cpu.set(op.m, u64::from(!is_there));
}

pub(super) fn decode(word: Word) -> Option<Op> {
    let (is_plain, is_load) = (word.has(23), word.has(22));
    if word.has(21) {
        return is_plain.then(|| super::atomic::decode_exchange_if(word));
    }
    let size = word.bits(31, 30);
    let run = match (is_plain, is_load) {
        (true, true) => load_of(size, false)?,
        (true, false) => store_of(size),
        (false, true) => by_size(
            size,
            [
                straight(load_watching::<u8>),
                straight(load_watching::<u16>),
                straight(load_watching::<u32>),
                straight(load_watching::<u64>),
            ],
        ),
        (false, false) => by_size(
            size,
            [
                straight(store_if_watched::<u8>),
                straight(store_if_watched::<u16>),
                straight(store_if_watched::<u32>),
                straight(store_if_watched::<u64>),
            ],
        ),
    };
    Some(Op {
        d: if is_load {
            written_to(word.d())
        } else {
            read_from(word.d())
        },
        n: word.n(),
        m: written_to(word.m()),
        ..Op::with(run)
    })
}

pub(super) fn decode_near(word: Word) -> Option<Op> {
    let (size, what) = (word.bits(31, 30), word.bits(23, 22));
    let run = match what {
        0 => store_of(size),
        1 => load_of(size, false)?,
        2 => load_of(size, true)?,
        _ => match size {
            0 => straight(load::<Half<i8>>),
            1 => straight(load::<Half<i16>>),
            _ => return None,
        },
    };
    Some(Op {
        d: if what == 0 {
            read_from(word.d())
        } else {
            written_to(word.d())
        },
        n: word.n(),
        number: word.signed(20, 12) as u64,
        ..Op::with(run)
    })
}

pub(super) fn load_of(size: u32, is_signed: bool) -> Option<Run> {
    Some(match (size, is_signed) {
        (0, false) => straight(load::<u8>),
        (1, false) => straight(load::<u16>),
        (2, false) => straight(load::<u32>),
        (3, false) => straight(load::<u64>),
        (0, true) => straight(load::<i8>),
        (1, true) => straight(load::<i16>),
        (2, true) => straight(load::<i32>),
        _ => return None,
    })
}

fn store_of(size: u32) -> Run {
    by_size(
        size,
        [
            straight(store::<u8>),
            straight(store::<u16>),
            straight(store::<u32>),
            straight(store::<u64>),
        ],
    )
}

fn by_size(size: u32, runs: [Run; 4]) -> Run {
    runs[size as usize % 4]
}
