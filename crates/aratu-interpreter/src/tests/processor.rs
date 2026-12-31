use std::collections::BTreeSet;

use super::every;
use super::native::{OF_THE_SYSTEM, Processor, REGISTERS, Registers, trying};
use crate::cpu::Cpu;
use crate::decode::{Here, decode};
use crate::op::{At, Op, Word};
use crate::program::run;

const ROUNDS: usize = 6;

pub(super) struct Dice(u64);

impl Dice {
    pub(super) fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub(super) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn whole(&mut self) -> u64 {
        const EDGES: [u64; 7] = [
            0,
            1,
            u64::MAX,
            1 << 63,
            i64::MAX as u64,
            0x7fff_ffff,
            0xffff_ffff_8000_0000,
        ];
        let any = self.next();
        match any % 12 {
            edge @ 0..7 => EDGES[edge as usize],
            7 => any >> 40,
            _ => self.next(),
        }
    }

    fn half_of_vector(&mut self) -> u64 {
        const EDGES: [f64; 7] = [
            0.0,
            -0.0,
            1.0,
            f64::NAN,
            f64::INFINITY,
            f64::MIN_POSITIVE,
            2.5,
        ];
        let any = self.next();
        let pair = |first: f32, second: f32| {
            u64::from(first.to_bits()) << 32 | u64::from(second.to_bits())
        };
        match any % 16 {
            edge @ 0..7 => EDGES[edge as usize].to_bits(),
            7 => ((any >> 50) as f64 / 7.0).to_bits(),
            8 => (-((any >> 45) as f64)).to_bits(),
            9 => pair(1.5, (any >> 50) as f32),
            10 => pair((any >> 40) as f32 / 3.0, -2.25),
            11 => pair(f32::NAN, f32::INFINITY),
            12 => 1,
            _ => self.next(),
        }
    }

    pub(super) fn vector(&mut self) -> u128 {
        u128::from(self.half_of_vector()) << 64 | u128::from(self.half_of_vector())
    }

    pub(super) fn registers(&mut self) -> Registers {
        let mut registers = Registers {
            x: std::array::from_fn(|_| self.whole()),
            v: std::array::from_fn(|_| self.vector()),
            flags: (self.next() & 15) << 28,
        };
        registers.x[31] = 0;
        registers
    }
}

pub(super) fn is_memory(word: Word) -> bool {
    word.has(27) && !word.has(25)
}

fn is_branch(word: Word) -> bool {
    word.bits(28, 26) == 0b101
}

fn is_address(word: Word) -> bool {
    word.bits(28, 24) == 0b10000
}

fn is_arithmetic(word: Word) -> bool {
    !is_memory(word) && !is_branch(word) && !is_address(word) && word.bits(28, 27) != 0
}

fn on_usual_registers(word: Word) -> Word {
    let is_sum = word.bits(28, 23) == 0b100010 || word.bits(28, 24) == 0b01011 && word.has(21);
    let is_mask = word.bits(28, 23) == 0b100100;
    let mut usual = word.0;
    if is_sum && word.n() == 31 {
        usual = usual & !(31 << 5) | 9 << 5;
    }
    if (is_sum || is_mask) && word.d() == 31 {
        usual = usual & !31 | 7;
    }
    Word(usual)
}

pub(super) fn has_register_of_system(word: Word) -> bool {
    let is_vector = word.bits(27, 25) == 0b111;
    let given = [word.d(), word.n(), word.a(), word.m()];
    given[..if is_vector { 2 } else { 4 }].contains(&OF_THE_SYSTEM)
}

fn stop(_: &mut Cpu, _: At) -> At {
    At::END
}

pub(super) fn run_one(word: Word, registers: &mut Registers) -> bool {
    let here = Here {
        start: 0,
        index: 0,
        count: 1,
        at: None,
        leads_away: false,
    };
    let Some(op) = decode(word, here) else {
        return false;
    };
    let ops = [op, Op::with(stop)];
    trying(word.0);
    let mut cpu = registers.cpu();
    run(&mut cpu, At::from_address(ops.as_ptr() as u64));
    *registers = Registers::of(&cpu);
    true
}

fn does_as_the_processor(words: &BTreeSet<u32>) -> Vec<String> {
    let processor = Processor::new();
    let mut dice = Dice::new(0x1234_5678_9abc_def1);
    let mut wrong = Vec::new();
    for word in words {
        let word = on_usual_registers(Word(*word));
        for _ in 0..ROUNDS {
            let before = dice.registers();
            let (mut own, mut right) = (before.clone(), before.clone());
            if !run_one(word, &mut own) {
                wrong.push(format!("{:08x} is not known", word.0));
                break;
            }
            processor.step(word.0, &mut right);
            own.x[usize::from(OF_THE_SYSTEM)] = right.x[usize::from(OF_THE_SYSTEM)];
            own.x[31] = right.x[31];
            if own != right {
                wrong.push(difference(word, &own, &right));
                break;
            }
        }
    }
    wrong
}

pub(super) fn difference(word: Word, own: &Registers, right: &Registers) -> String {
    let of_x = (0..REGISTERS.into()).filter(|name| own.x[*name] != right.x[*name]);
    let of_x = of_x.map(|name| format!("x{name} is {:x} and not {:x}", own.x[name], right.x[name]));
    let of_v = (0..32).filter(|name| own.v[*name] != right.v[*name]);
    let of_v = of_v.map(|name| format!("v{name} is {:x} and not {:x}", own.v[name], right.v[name]));
    let told: Vec<String> = of_x.chain(of_v).collect();
    let flags = [own.flags, right.flags].map(|flags| flags >> 28);
    format!("{:08x}: {}, flags {flags:?}", word.0, told.join(", "))
}

fn assert_none(wrong: &[String], count: usize) {
    let shown = &wrong[..wrong.len().min(20)];
    assert!(
        wrong.is_empty(),
        "{} of {count}:\n{}",
        wrong.len(),
        shown.join("\n")
    );
}

#[test]
fn the_arithmetic_of_this_program_is_that_of_the_processor() {
    let words: BTreeSet<u32> = every::of_this_program()
        .filter(|word| is_arithmetic(Word(*word)) && !has_register_of_system(Word(*word)))
        .collect();
    assert!(words.len() > 10_000, "{} instructions", words.len());
    assert_none(&does_as_the_processor(&words), words.len());
}

#[test]
fn each_instruction_for_vectors_floats_and_flags_does_as_the_processor() {
    let words: BTreeSet<u32> = every::for_vectors().collect();
    assert!(words.len() > 1_000, "{} instructions", words.len());
    assert_none(&does_as_the_processor(&words), words.len());
}

#[test]
fn what_is_done_without_the_instruction_itself_is_right_too() {
    let words: BTreeSet<u32> = every::with_numbers_for_vectors()
        .filter(|word| run_one(Word(*word), &mut Dice::new(1).registers()))
        .collect();
    assert!(words.len() > 8_000, "{} instructions", words.len());
    assert_none(&does_as_the_processor(&words), words.len());
}
