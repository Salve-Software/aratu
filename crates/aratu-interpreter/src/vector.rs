//! Vectors and floats. The processor does the arithmetic by the very instructions, which the program has with
//! registers of its own.

mod constant;
mod element;
mod fixed;
mod float;
mod half;
mod lane;
#[cfg_attr(not(target_arch = "aarch64"), path = "vector/no_native.rs")]
pub(crate) mod native;
mod shift;
mod table;

use crate::cpu::Cpu;
use crate::op::{Op, Word};
use native::Table;

fn apply(cpu: &mut Cpu, op: &Op) {
    let given = [op.d, op.n, op.m, op.a].map(|name| cpu.v(name));
    cpu.set_v(op.d, native::apply(op.number, given));
}

pub(crate) fn decode(word: Word) -> Option<Op> {
    if word.has(28) && !word.has(30) {
        return float::decode(word);
    }
    if word.has(31) {
        return of_four(word);
    }
    if word.has(24) {
        return match word.has(10) {
            false => element::decode(word),
            true if word.bits(23, 19) == 0 && !word.has(28) => constant::decode(word),
            true if !word.has(23) => shift::decode(word),
            true => None,
        };
    }
    if word.has(21) {
        with_a_size(word)
    } else {
        without_a_size(word)
    }
}

fn operation(table: Table, index: u32, word: Word) -> Op {
    Op {
        d: word.d(),
        n: word.n(),
        m: word.m(),
        a: word.a(),
        number: native::address(table, index),
        ..Op::new(apply)
    }
}

fn index(word: Word, (high, low): (u32, u32)) -> u32 {
    let of_all = if word.has(28) { 0 } else { word.bits(30, 30) };
    let first = of_all << 3 | word.bits(29, 29) << 2 | word.bits(23, 22);
    first << (high - low + 1) | word.bits(high, low)
}

fn with_a_size(word: Word) -> Option<Op> {
    let is_one_lane = word.has(28);
    let choose = |one, all| if is_one_lane { one } else { all };
    if word.has(10) {
        let table = choose(Table::OneSame, Table::Same);
        return Some(operation(table, index(word, (15, 11)), word));
    }
    if !word.has(11) {
        let table = choose(Table::OneDifferent, Table::Different);
        return Some(operation(table, index(word, (15, 12)), word));
    }
    let table = match word.bits(20, 17) {
        0b0000 => choose(Table::OneAlone, Table::Alone),
        0b1000 => choose(Table::Pair, Table::Across),
        0b1100 => return half::decode(word),
        0b0100 if word.bits(23, 22) == 0 && word.bits(16, 14) == u32::from(!is_one_lane) => {
            let table = choose(Table::Digest, Table::Cipher);
            return Some(operation(table, word.bits(13, 12), word));
        }
        _ => return None,
    };
    Some(operation(table, index(word, (16, 12)), word))
}

fn without_a_size(word: Word) -> Option<Op> {
    let is_one_lane = word.has(28);
    let has_no_kind = word.bits(23, 22) == 0;
    match (word.has(15), word.bits(11, 10)) {
        (false, 0b01 | 0b11) if has_no_kind => lane::decode(word),
        (true, 0b01 | 0b11) => {
            let table = if is_one_lane {
                Table::OneExtra
            } else {
                Table::Extra
            };
            Some(operation(table, index(word, (14, 11)), word))
        }
        (false, 0b00) if is_one_lane && has_no_kind && !word.has(29) => {
            Some(operation(Table::DigestOfThree, word.bits(14, 12), word))
        }
        (false, 0b10) if !is_one_lane && !word.has(29) => {
            let index = word.bits(30, 30) << 5 | word.bits(23, 22) << 3 | word.bits(14, 12);
            Some(operation(Table::Permute, index, word))
        }
        (false, _) if !is_one_lane && has_no_kind => table::decode(word),
        _ => None,
    }
}

fn of_four(word: Word) -> Option<Op> {
    let is_known = word.bits(31, 22) == 0b11_0011_1000 && !word.has(15);
    is_known.then(|| operation(Table::Four, word.bits(21, 21), word))
}
