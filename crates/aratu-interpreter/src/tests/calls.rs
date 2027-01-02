use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::{env, fs, slice, thread};

use object::{Object, ObjectSection, ObjectSymbol, SectionKind};

use super::native::{PLACE_IN_CODE, place_in_code};
use super::samples;
use crate::bridge::room::{count_of_segments, fill_with_anything};
use crate::op::Word;
use crate::program::{Called, Function, Functions, Piece, Place, Program, Reference, Way};

const SEEDS: [u64; 4] = [1, 0x9e37_79b9_7f4a_7c15, u64::MAX, 0x0123_4567_89ab_cdef];
const DEPTH: u64 = 3_000;

fn this_program() -> Vec<u8> {
    fs::read(env::current_exe().expect("this program")).expect("its file")
}

fn known_place(object: &object::File<'_>) -> u64 {
    let is_known = |symbol: &object::Symbol<'_, '_>| {
        let name = symbol.name().unwrap_or_default();
        name.trim_start_matches('_') == PLACE_IN_CODE
    };
    let known = object.symbols().find(is_known);
    known.expect("a place in the code").address()
}

pub(super) fn functions() -> &'static BTreeMap<u64, usize> {
    static FUNCTIONS: OnceLock<BTreeMap<u64, usize>> = OnceLock::new();
    FUNCTIONS.get_or_init(|| {
        let file = this_program();
        let object = object::File::parse(&*file).expect("a program");
        let known = known_place(&object);
        let has_it = |section: &object::Section<'_, '_>| {
            let is_inside =
                (section.address()..section.address() + section.size()).contains(&known);
            section.kind() == SectionKind::Text && is_inside
        };
        let code = object.sections().find(has_it).expect("its code");
        let (from, to) = (code.address(), code.address() + code.size());
        let inside = object.symbols().filter(ObjectSymbol::is_definition);
        let starts: BTreeSet<u64> = inside
            .filter_map(|symbol| Some(symbol.address()).filter(|at| (from..to).contains(at)))
            .collect();
        let slide = place_in_code().wrapping_sub(known);
        let ends = starts.iter().skip(1).copied().chain([to]);
        let sizes = starts
            .iter()
            .zip(ends)
            .map(|(start, end)| (start + slide, (end - start) as usize / 4));
        sizes.collect()
    })
}

pub(super) fn words(start: u64) -> &'static [u32] {
    let count = functions()[&start];
    // SAFETY: this program has a function here, with so many instructions.
    unsafe { slice::from_raw_parts(start as *const u32, count) }
}

fn leads_to(word: Word, at: u64) -> Option<u64> {
    let is_direct = word.bits(30, 26) == 0b00101;
    is_direct.then(|| at.wrapping_add_signed(4 * word.signed(25, 0)))
}

// What the program has says itself where it leads, but for calls of what is copied too.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum From {
    Elsewhere,
    TheProgram,
}

struct Copied {
    from: From,
    numbers: BTreeMap<u64, u32>,
    order: Vec<u64>,
}

impl Copied {
    fn new(first: u64, from: From) -> Self {
        let mut this = Self {
            from,
            numbers: BTreeMap::new(),
            order: Vec::new(),
        };
        this.add(first);
        let mut next = 0;
        while let Some(start) = this.order.get(next).copied() {
            for (index, word) in words(start).iter().enumerate() {
                let to = leads_to(Word(*word), start + 4 * index as u64);
                if let Some(to) = to.filter(|to| functions().contains_key(to)) {
                    this.add(to);
                }
            }
            next += 1;
        }
        this
    }

    fn add(&mut self, start: u64) {
        let is_known = |function: &u64| {
            let alone = Copied {
                from: self.from,
                numbers: BTreeMap::new(),
                order: vec![*function],
            };
            Program::check(&alone).is_ok()
        };
        if !self.numbers.contains_key(&start) && is_known(&start) {
            self.numbers.insert(start, self.order.len() as u32);
            self.order.push(start);
        }
    }

    fn references(&self, start: u64) -> Vec<Reference> {
        const PAGE: u64 = 0xfff;
        let of_one = |(index, word): (usize, &u32)| {
            let (word, at) = (Word(*word), start + 4 * index as u64);
            let end = start + 4 * words(start).len() as u64;
            let is_address = word.bits(28, 24) == 0b10000;
            let (way, to) = if is_address && !word.has(31) {
                let bytes = word.signed(23, 5) << 2 | i64::from(word.bits(30, 29));
                let to = at.wrapping_add_signed(bytes);
                if (start..end).contains(&to) {
                    return None;
                }
                (Way::Whole, to)
            } else if is_address {
                let pages = word.signed(23, 5) << 2 | i64::from(word.bits(30, 29));
                (Way::Page, (at & !PAGE).wrapping_add_signed(pages << 12))
            } else {
                let to = leads_to(word, at)?;
                if !word.has(31) && (start..end).contains(&to) {
                    return None;
                }
                (Way::Whole, to)
            };
            let function = self.numbers.get(&to).filter(|_| way == Way::Whole);
            let is_said = way == Way::Page || word.bits(31, 26) == 0b10_0101;
            if self.from == From::TheProgram && is_said && function.is_none() {
                return None;
            }
            Some(Reference {
                word: index as u32,
                way,
                to: function.map_or(Place::Address(to), |number| Place::Function(*number)),
            })
        };
        words(start).iter().enumerate().filter_map(of_one).collect()
    }
}

impl Functions for Copied {
    fn count(&self) -> usize {
        self.order.len()
    }

    fn read(&self, number: usize) -> Function<'_> {
        let start = self.order[number];
        let (first, rest) = words(start).split_at(words(start).len() / 2);
        let piece = |words, at| Piece {
            words,
            at: (self.from == From::TheProgram).then_some(at),
        };
        let after = start + 4 * first.len() as u64;
        Function {
            pieces: vec![piece(first, start), piece(rest, after)],
            references: self.references(start),
        }
    }
}

impl Copied {
    fn entry(self) -> u64 {
        Program::check(&self).expect("functions that can be run");
        // SAFETY: they are functions of this very program, and lead where they do there.
        let program = unsafe { Program::load(Box::new(self)) };
        program.entry(0).expect("an entry")
    }
}

pub(super) fn as_data(sample: fn(u64) -> u64, from: From) -> fn(u64) -> u64 {
    let entry = Copied::new(sample as *const () as u64, from).entry();
    // SAFETY: the entry is called as the sample is.
    unsafe { std::mem::transmute::<u64, fn(u64) -> u64>(entry) }
}

fn assert_same(sample: fn(u64) -> u64) {
    for from in [From::Elsewhere, From::TheProgram] {
        let as_data = as_data(sample, from);
        for seed in SEEDS {
            assert_eq!(as_data(seed), sample(seed), "with {seed:#x}");
        }
    }
}

// One that calls the next instead of jumping to it has to come back, and has something on the stack until then.
#[cfg(last_calls_are_jumps)]
#[test]
fn an_operation_that_goes_on_never_comes_back() {
    const RETURN: u32 = 0xd65f_03c0;
    let file = this_program();
    let object = object::File::parse(&*file).expect("a program");
    let slide = place_in_code().wrapping_sub(known_place(&object));
    let goes_on = |name: &&str| name.contains("8straight3run");
    let all: Vec<(&str, u64)> = object
        .symbols()
        .filter_map(|symbol| {
            Some((
                symbol.name().ok().filter(goes_on)?,
                symbol.address() + slide,
            ))
        })
        .collect();
    assert!(all.len() > 200, "{} operations", all.len());
    let comes_back = |(_, start): &&(&str, u64)| words(*start).contains(&RETURN);
    let wrong: Vec<_> = all.iter().filter(comes_back).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn numbers_and_rows_come_to_the_same() {
    assert_same(samples::numbers);
    assert_same(samples::sorting);
    assert_same(samples::rows);
}

#[test]
fn texts_are_written_sorted_and_read_the_same() {
    assert_same(samples::texts);
}

#[test]
fn maps_have_the_same_in_them() {
    assert_same(samples::maps);
}

#[test]
fn floats_have_the_same_bits() {
    assert_same(samples::floats);
}

#[test]
fn a_call_begins_right_whatever_was_in_its_room() {
    let samples = [
        samples::rows,
        samples::texts,
        samples::maps,
        samples::floats,
        samples::arguments,
    ];
    for sample in samples {
        let as_data = as_data(sample, From::TheProgram);
        as_data(1);
        for seed in SEEDS {
            fill_with_anything();
            assert_eq!(as_data(seed), sample(seed), "with {seed:#x}");
        }
    }
}

#[test]
fn methods_are_found_by_their_tables() {
    assert_same(samples::shapes);
}

#[test]
fn a_function_calls_itself() {
    assert_same(samples::recursion);
}

#[test]
fn arguments_arrive_in_registers_and_on_the_stack() {
    assert_same(samples::arguments);
}

#[test]
fn threads_share_what_they_do() {
    assert_same(samples::threads);
}

#[test]
fn what_a_thread_does_as_it_ends_can_be_data_too() {
    type Sample = fn(u64) -> u64;
    static ENDED: AtomicU64 = AtomicU64::new(0);

    struct AtTheEnd(Cell<Option<Sample>>);

    impl Drop for AtTheEnd {
        fn drop(&mut self) {
            let told = self.0.get().map(|recursion| recursion(7));
            ENDED.store(told.unwrap_or_default(), Ordering::SeqCst);
        }
    }

    thread_local! {
        static AT_THE_END: AtTheEnd = const { AtTheEnd(Cell::new(None)) };
    }

    let recursion = as_data(samples::recursion, From::TheProgram);
    for seed in 0..200 {
        recursion(seed);
    }
    assert_eq!(count_of_segments(), 1, "each call has the room of the last");
    let ended = thread::spawn(move || {
        AT_THE_END.with(|at_the_end| at_the_end.0.set(Some(recursion)));
        recursion(3)
    });
    let before = ended.join().expect("nothing broke");
    assert_eq!(before, samples::recursion(3));
    assert_eq!(ENDED.load(Ordering::SeqCst), samples::recursion(7));
}

// Where they would go on in the program, as the way back of each is the instruction after its call.
fn ways_back(program: Program, starts: &[u64]) -> Vec<u64> {
    let calls = program.calls(24).into_iter();
    let ways = calls.map(|call| match call {
        Called::Address(address) => address,
        Called::Function { number, word } => starts[number] + 4 * (word as u64 + 1),
    });
    ways.collect()
}

#[test]
fn a_thread_tells_its_calls_also_those_of_functions_that_came_as_data() {
    type Sample = fn(u64, fn(u64) -> u64) -> u64;
    static PROGRAM: OnceLock<(Program, Vec<u64>)> = OnceLock::new();
    static TOLD: Mutex<Vec<Vec<u64>>> = Mutex::new(Vec::new());

    fn tell(name: u64) -> u64 {
        let (program, starts) = PROGRAM.get().expect("a program");
        let ways = ways_back(*program, starts);
        TOLD.lock().expect("one thread").push(ways);
        name
    }

    #[inline(never)]
    fn told_by(sample: Sample) -> Vec<Vec<u64>> {
        sample(7, tell);
        std::mem::take(&mut *TOLD.lock().expect("one thread"))
    }

    let sample = samples::through_a_harbor as Sample as *const () as u64;
    let copied = Copied::new(sample, From::TheProgram);
    let starts = copied.order.clone();
    assert!(starts.len() >= 2, "both of them");
    Program::check(&copied).expect("functions that can be run");
    // SAFETY: they are functions of this very program, and lead where they do there.
    let program = unsafe { Program::load(Box::new(copied)) };
    let entry = program.entry(0).expect("an entry");
    assert!(PROGRAM.set((program, starts)).is_ok());
    // SAFETY: the entry is called as the sample is.
    let as_data = unsafe { std::mem::transmute::<u64, Sample>(entry) };
    let [expected, told] = [samples::through_a_harbor, as_data].map(told_by);
    assert_eq!([expected.len(), told.len()], [2, 2]);
    for (expected, told) in expected.iter().zip(&told) {
        assert_eq!(told[..4], expected[..4], "up to who calls the sample");
        assert_eq!(
            told.len(),
            expected.len(),
            "and from there to where the thread begins"
        );
        assert!(told.len() > 8);
    }
}

#[test]
fn the_program_and_the_functions_call_each_other_as_deep_as_they_like() {
    type Sample = fn(u64) -> u64;
    static BACK: OnceLock<fn(u64, Sample) -> u64> = OnceLock::new();

    fn native(left: u64) -> u64 {
        let as_data = BACK.get().expect("the other");
        as_data(left, native)
    }

    fn all_native(left: u64) -> u64 {
        samples::through_another(left, all_native)
    }

    let through_another = samples::through_another as *const () as u64;
    let entry = Copied::new(through_another, From::Elsewhere).entry();
    // SAFETY: the entry is called as the sample is.
    let as_data = unsafe { std::mem::transmute::<u64, fn(u64, Sample) -> u64>(entry) };
    BACK.set(as_data).expect("the first time");
    assert_eq!(native(DEPTH), all_native(DEPTH));
    let count = count_of_segments();
    assert_eq!(native(DEPTH), all_native(DEPTH));
    assert_eq!(count_of_segments(), count, "it has the room of the first");
}
