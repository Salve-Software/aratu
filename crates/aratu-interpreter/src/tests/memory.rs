use std::collections::BTreeSet;

use super::every;
use super::native::{OF_THE_SYSTEM, Processor};
use super::processor::{Dice, difference, has_register_of_system, is_memory, run_one};
use crate::op::Word;

const ROUNDS: usize = 4;
const BYTES: usize = 65_536;

fn with_an_address_of_its_own(word: Word) -> Option<(Word, usize)> {
    let is_literal = word.bits(29, 27) == 0b011 && !word.has(24);
    let is_for_tags = word.bits(31, 24) == 0b1101_1001 && word.has(21);
    if is_literal || is_for_tags || has_register_of_system(word) {
        return None;
    }
    let others = [word.d(), word.a(), word.m()];
    let base = (3..17).find(|name| !others.contains(name))?;
    let is_index =
        word.bits(29, 27) == 0b111 && !word.has(24) && word.has(21) && word.bits(11, 10) == 2;
    let index = if is_index {
        word.m().into()
    } else {
        usize::from(base)
    };
    (index != 31).then_some((Word(word.0 & !(31 << 5) | u32::from(base) << 5), index))
}

fn is_prefetch(word: Word) -> bool {
    word.bits(31, 30) == 3 && word.bits(29, 27) == 0b111 && !word.has(26) && word.bits(23, 22) == 2
}

#[test]
fn memory_is_read_and_written_as_by_the_processor() {
    let words: BTreeSet<u32> = every::of_this_program()
        .filter(|word| is_memory(Word(*word)))
        .chain(every::for_lanes())
        .collect();
    assert!(words.len() > 5_000, "{} instructions", words.len());
    let processor = Processor::new();
    let mut dice = Dice::new(0x9e37_79b9_7f4a_7c15);
    let mut memory = vec![0_u128; BYTES / 16];
    let mut wrong = Vec::new();
    let mut tried = 0;
    for word in &words {
        let Some((word, index)) = with_an_address_of_its_own(Word(*word)) else {
            continue;
        };
        tried += 1;
        for _ in 0..ROUNDS {
            memory.fill_with(|| dice.vector());
            let before = memory.clone();
            let mut registers = dice.registers();
            registers.x[index] = dice.next() % 256;
            registers.x[usize::from(word.n())] = memory.as_ptr() as u64 + BYTES as u64 / 2;
            let (mut own, mut right) = (registers.clone(), registers);
            processor.step(word.0, &mut right);
            let after = std::mem::replace(&mut memory, before.clone());
            let base = memory.as_ptr() as u64;
            own.x[usize::from(word.n())] = base + BYTES as u64 / 2;
            if !run_one(word, &mut own) {
                wrong.push(format!("{:08x} is not known", word.0));
                break;
            }
            let moved = right.x[usize::from(word.n())].wrapping_sub(after.as_ptr() as u64);
            right.x[usize::from(word.n())] = base.wrapping_add(moved);
            own.x[usize::from(OF_THE_SYSTEM)] = right.x[usize::from(OF_THE_SYSTEM)];
            own.x[31] = right.x[31];
            if own != right && !is_prefetch(word) {
                wrong.push(difference(word, &own, &right));
                break;
            }
            if memory != after {
                wrong.push(format!("{:08x} writes something else", word.0));
                break;
            }
        }
    }
    let shown = &wrong[..wrong.len().min(20)];
    assert!(
        wrong.is_empty(),
        "{} of {tried}:\n{}",
        wrong.len(),
        shown.join("\n")
    );
}
