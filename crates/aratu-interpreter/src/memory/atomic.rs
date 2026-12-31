//! Values that are read and changed in one step.

use std::sync::atomic::Ordering::SeqCst;
use std::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, AtomicU64};

use super::ordered;
use crate::cpu::{Cpu, NOWHERE, ZERO, read_from, written_to};
use crate::op::{Op, Word};

const ADD: u8 = 0;
const CLEAR: u8 = 1;
const TURN: u8 = 2;
const SET: u8 = 3;
const SIGNED_MOST: u8 = 4;
const SIGNED_LEAST: u8 = 5;
const MOST: u8 = 6;
const LEAST: u8 = 7;
const SWAP: u8 = 8;
const LOAD: u32 = 12;

macro_rules! changes {
    ($change:ident, $exchange_if:ident, $atomic:ty, $kind:ty, $signed:ty) => {
        fn $change(cpu: &mut Cpu, op: &Op) {
            // SAFETY: a program is loaded for code that is right to share a value here.
            let shared = unsafe { <$atomic>::from_ptr(cpu.x(op.n) as *mut $kind) };
            let with = cpu.x(op.m) as $kind;
            let old = match op.kind {
                ADD => shared.fetch_add(with, SeqCst),
                CLEAR => shared.fetch_and(!with, SeqCst),
                TURN => shared.fetch_xor(with, SeqCst),
                SET => shared.fetch_or(with, SeqCst),
                SIGNED_MOST => shared.update(SeqCst, SeqCst, |old| {
                    (old as $signed).max(with as $signed) as $kind
                }),
                SIGNED_LEAST => shared.update(SeqCst, SeqCst, |old| {
                    (old as $signed).min(with as $signed) as $kind
                }),
                MOST => shared.fetch_max(with, SeqCst),
                LEAST => shared.fetch_min(with, SeqCst),
                _ => shared.swap(with, SeqCst),
            };
            cpu.set(op.d, old.into());
        }

        fn $exchange_if(cpu: &mut Cpu, op: &Op) {
            // SAFETY: a program is loaded for code that is right to share a value here.
            let shared = unsafe { <$atomic>::from_ptr(cpu.x(op.n) as *mut $kind) };
            let (old, new) = (cpu.x(op.m) as $kind, cpu.x(op.d) as $kind);
            let found = shared
                .compare_exchange(old, new, SeqCst, SeqCst)
                .unwrap_or_else(|found| found);
            cpu.set(op.a, found.into());
        }
    };
}

changes!(change_8, exchange_8_if, AtomicU8, u8, i8);
changes!(change_16, exchange_16_if, AtomicU16, u16, i16);
changes!(change_32, exchange_32_if, AtomicU32, u32, i32);
changes!(change_64, exchange_64_if, AtomicU64, u64, i64);

pub(super) fn decode(word: Word) -> Option<Op> {
    let size = word.bits(31, 30);
    let kind = word.bits(15, 12);
    let mut op = Op {
        d: written_to(word.d()),
        n: word.n(),
        m: read_from(word.m()),
        kind: kind as u8,
        ..match size {
            0 => Op::new(change_8),
            1 => Op::new(change_16),
            2 => Op::new(change_32),
            _ => Op::new(change_64),
        }
    };
    if kind == LOAD {
        op.run = ordered::load_of(size, false)?;
        return Some(op);
    }
    (kind <= u32::from(SWAP)).then_some(op)
}

pub(super) fn decode_exchange_if(word: Word) -> Op {
    let expected = read_from(word.m());
    Op {
        d: read_from(word.d()),
        n: word.n(),
        m: expected,
        a: if expected == ZERO { NOWHERE } else { expected },
        ..match word.bits(31, 30) {
            0 => Op::new(exchange_8_if),
            1 => Op::new(exchange_16_if),
            2 => Op::new(exchange_32_if),
            _ => Op::new(exchange_64_if),
        }
    }
}
