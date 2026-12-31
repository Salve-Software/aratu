//! A program of which `cfg(is_after)` changes many parts. It shows the same with a patch as when it is built with that.

#[cfg(all(is_after, not(target_os = "linux")))]
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock, mpsc};
use std::thread;

use aratu_patch::{Called, Loaded, Patch};
use pier::Boat;

static STEPS: [fn(i64) -> i64; 4] = [double, less, square, |value| value ^ 0x55];
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static FIRST: AtomicU64 = AtomicU64::new(if cfg!(is_after) { 70 } else { 7 });
static TIDES: LazyLock<BTreeMap<&str, u32>> = LazyLock::new(|| {
    let mut tides = BTreeMap::from([("high", 6), ("low", 12)]);
    if cfg!(is_after) {
        tides.insert("slack", 3);
    }
    tides
});
static SQUARES: [u32; 400] = squares();
static KEPT: OnceLock<String> = OnceLock::new();
static LOADED: OnceLock<Loaded> = OnceLock::new();

#[cfg(is_after)]
static ONLY_NOW: Mutex<BTreeMap<u8, String>> = Mutex::new(BTreeMap::new());

#[cfg(all(is_after, not(target_os = "linux")))]
thread_local! {
    static ALSO_NOW: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
    static WITH_A_TEXT: Cell<&'static str> = const { Cell::new("moored") };
}

const fn squares() -> [u32; 400] {
    let mut all = [0; 400];
    let mut index = 0;
    while index < all.len() {
        all[index] = (index * index) as u32 + if cfg!(is_after) && index == 77 { 1 } else { 0 };
        index += 1;
    }
    all
}

// These are told apart by where they are, and have the same in them.
static PORT: u8 = 0;
static STARBOARD: u8 = 0;
#[cfg(is_after)]
static ASTERN: u8 = 0;

#[inline(never)]
fn side_of(mark: &u8) -> &'static str {
    match mark {
        mark if std::ptr::eq(mark, &PORT) => "port",
        mark if std::ptr::eq(mark, &STARBOARD) => "starboard",
        _ => "neither",
    }
}

// A linker puts these one after another, wherever they are in the code.
#[used]
#[cfg_attr(target_vendor = "apple", unsafe(link_section = "__DATA_CONST,piers"))]
#[cfg_attr(not(target_vendor = "apple"), unsafe(link_section = "piers"))]
static FIRST_PIER: u32 = 30;
#[used]
#[cfg_attr(target_vendor = "apple", unsafe(link_section = "__DATA_CONST,piers"))]
#[cfg_attr(not(target_vendor = "apple"), unsafe(link_section = "piers"))]
static OTHER_PIER: u32 = 12;

unsafe extern "C" {
    #[cfg_attr(target_vendor = "apple", link_name = "\u{1}section$start$__DATA_CONST$piers")]
    #[cfg_attr(not(target_vendor = "apple"), link_name = "__start_piers")]
    static FIRST_OF_PIERS: u32;
    #[cfg_attr(target_vendor = "apple", link_name = "\u{1}section$end$__DATA_CONST$piers")]
    #[cfg_attr(not(target_vendor = "apple"), link_name = "__stop_piers")]
    static END_OF_PIERS: u32;
}

#[inline(never)]
fn length_of_piers() -> u32 {
    let piers = (&raw const FIRST_OF_PIERS)..(&raw const END_OF_PIERS);
    let count = (piers.end as usize - piers.start as usize) / size_of::<u32>();
    // SAFETY: the linker puts the piers there, and nothing else.
    let lengths = unsafe { std::slice::from_raw_parts(piers.start, count) };
    let unit = if cfg!(is_after) { 100 } else { 1 };
    lengths.iter().sum::<u32>() * unit
}

#[unsafe(no_mangle)]
static BUOY: [u8; if cfg!(is_after) { 2 } else { 1 }] = [7; _];

// They begin alike, and one of them is read from its middle on, too.
const NORTH: &[u64; 12] = &[31, 41, 59, 26, 53, 58, 1, 2, 3, 4, 5, 6];
const DEPTHS: &[u64; 12] = &[31, 41, 59, 26, 53, 58, 97, 93, 23, 84, 62, 64];
const SOUTH: &[u64; 12] = &[31, 41, 59, 26, 53, 58, 6, 5, 4, 3, 2, 1];

#[inline(never)]
fn show_north() {
    println!("{NORTH:?}");
}

#[inline(never)]
fn show_past_the_middle() {
    println!("{:?}", &DEPTHS[6..]);
}

#[inline(never)]
fn show_south() {
    println!("{SOUTH:?}");
}

#[inline(never)]
fn deeper(depths: &[u64; 12], more: u64) -> [u64; 12] {
    let mut depths = *depths;
    depths[3] += if cfg!(is_after) { more * 2 } else { more };
    depths
}

fn log(text: impl Into<String>) {
    LOG.lock().expect("one thread at a time").push(text.into());
}

#[inline(never)]
fn double(value: i64) -> i64 {
    value * 2
}

#[inline(never)]
fn less(value: i64) -> i64 {
    tell_calls();
    if cfg!(is_after) { value - 10 } else { value - 1 }
}

#[inline(never)]
fn tell_calls() {
    let calls = LOADED.get().map(|loaded| loaded.calls(32));
    for call in calls.unwrap_or_default() {
        match call {
            Called::Address(_) => eprintln!("the program"),
            Called::New(place) => eprintln!("{place:x}"),
        }
    }
}

#[inline(never)]
fn square(value: i64) -> i64 {
    value.wrapping_mul(value)
}

#[inline(never)]
fn in_steps(mut value: i64, steps: &[fn(i64) -> i64]) -> i64 {
    for step in steps {
        value = step(value);
    }
    value
}

#[derive(Debug)]
struct Dinghy(f64);

#[derive(Debug)]
struct Barge {
    parts: Vec<f64>,
}

impl Boat for Dinghy {
    fn length(&self) -> f64 {
        self.0
    }
}

impl Boat for Barge {
    fn length(&self) -> f64 {
        let whole: f64 = self.parts.iter().sum();
        if cfg!(is_after) { whole + 100.5 } else { whole }
    }
}

#[cfg(is_after)]
#[derive(Debug)]
struct Ferry;

#[cfg(is_after)]
impl Boat for Ferry {
    fn length(&self) -> f64 {
        55.0
    }

    fn hail(&self) -> String {
        "a ferry, which came later".into()
    }
}

struct Rope(&'static str);

impl Drop for Rope {
    fn drop(&mut self) {
        let done = if cfg!(is_after) { "is coiled" } else { "is cut" };
        log(format!("{} {done}", self.0));
    }
}

#[inline(never)]
fn weekday(day: u32) -> &'static str {
    match day {
        0 => "Monday",
        1 => "Tuesday",
        2 => "Wednesday",
        3 if cfg!(is_after) => "Thor's day",
        3 => "Thursday",
        4 => "Friday",
        5 => "Saturday",
        6 => "Sunday",
        7 => "again",
        _ => "never",
    }
}

#[inline(never)]
fn kind_of(value: u32) -> u64 {
    match value % 11 {
        0 => u64::from(value) << 3,
        1 => u64::from(value.count_ones()),
        2 => u64::from(value.swap_bytes()),
        3 => 77,
        4 if cfg!(is_after) => 4_444,
        4 => 4,
        5 => u64::from(value).pow(2),
        6 => u64::from(value) % 13,
        7 => u64::from(value.reverse_bits()),
        8 => 8_888_888_888,
        9 => u64::from(value.rotate_left(7)),
        _ => 10,
    }
}

#[inline(never)]
fn is_even(value: u32) -> bool {
    value == 0 || is_odd(value - 1)
}

#[inline(never)]
fn is_odd(value: u32) -> bool {
    if cfg!(is_after) && value == 5 {
        return is_even(value);
    }
    value != 0 && is_even(value - 1)
}

#[inline(never)]
fn mean(values: &[f32]) -> f32 {
    let sum: f32 = values.iter().map(|value| value * value).sum();
    let mean = sum / values.len() as f32;
    if cfg!(is_after) { mean.sqrt() } else { mean }
}

#[cfg(is_after)]
#[inline(never)]
fn what_the_program_never_did(seed: u64) -> String {
    let large = u128::from(seed).pow(2) / 1_000_003 + u128::from(seed) % 97;
    let signed = -(seed as i128) / 12_345;
    let path = std::path::Path::new("/tide/../harbor/map.txt");
    let parts: Vec<_> = path.components().map(|part| format!("{part:?}")).collect();
    let float = (seed as f64).ln().tanh().mul_add(3.0, 0.125);
    format!("{large} {signed} {} {float:.6} {:e}", parts.join(" "), float.cbrt())
}

#[inline(never)]
fn berths() -> Vec<(u64, String)> {
    let berths: HashMap<u64, String> = (0..50).map(|berth| (berth, format!("b{berth}"))).collect();
    let every = if cfg!(is_after) { 17 } else { 23 };
    let mut some: Vec<_> = berths.into_iter().filter(|(berth, _)| berth % every == 3).collect();
    some.sort();
    some
}

#[inline(never)]
fn on_threads() -> Vec<u64> {
    let (tell, told) = mpsc::channel();
    let threads: Vec<_> = (0..4_u64)
        .map(|number| {
            let tell = tell.clone();
            thread::spawn(move || {
                pier::count_on_thread(number);
                let own = if cfg!(is_after) { number * 1_000 } else { number };
                tell.send(pier::count_on_thread(own)).expect("somebody hears it");
            })
        })
        .collect();
    drop(tell);
    let mut all: Vec<u64> = told.iter().collect();
    for thread in threads {
        thread.join().expect("nothing broke");
    }
    all.sort_unstable();
    all
}

#[inline(never)]
fn show_all() {
    println!("{}", if cfg!(is_after) { "The harbor is open again" } else { "The harbor is closed" });
    println!("{} {} {}", pier::count(), pier::count(), FIRST.fetch_add(1, Ordering::Relaxed));
    println!("{}", in_steps(9, std::hint::black_box(&STEPS)));
    let mut boats: Vec<Box<dyn Boat>> = vec![Box::new(Dinghy(3.2)), Box::new(Barge { parts: vec![20.0, 9.5] })];
    #[cfg(is_after)]
    boats.insert(1, Box::new(Ferry));
    println!("{:?}", pier::longest(&boats));
    println!("{:?}", boats.iter().map(|boat| boat.hail()).collect::<Vec<_>>());
    boats.clear();
    println!("{:?}", (0..9).map(weekday).collect::<Vec<_>>());
    println!("{:?}", (90..112).map(kind_of).collect::<Vec<_>>());
    println!("{} {}", is_even(8), is_odd(4));
    let values: Vec<f32> = (0..100).map(|index| index as f32 / 7.0).collect();
    println!("{} {}", mean(&values), pier::largest(&values));
    println!("{} {}", pier::largest(&["b", "c", "a"]), pier::largest(&[3_u8, 9, 4]));
    println!("{:?} {}", *TIDES, TIDES.len());
    println!("{} {}", SQUARES[77], SQUARES.iter().map(|value| u64::from(*value)).sum::<u64>());
    println!("{}", KEPT.get_or_init(|| format!("kept {}", if cfg!(is_after) { "anew" } else { "once" })));
    drop((Rope("the first"), Rope("the second")));
    let mut words = ["mast", "Oar", "keel", "Boom", "anchor"];
    #[cfg(is_after)]
    words.sort_by_key(|word| word.to_uppercase());
    #[cfg(not(is_after))]
    words.sort_by_key(|word| word.len());
    println!("{words:?}");
    let steps: Vec<Box<dyn Fn(u32) -> u32>> = vec![
        #[cfg(is_after)]
        Box::new(|value| value + 1_000),
        Box::new(|value| value + 1),
        Box::new(|value| value * 3),
    ];
    println!("{}", steps.iter().fold(5, |value, step| step(value)));
    pier::note("first");
    pier::note("second");
    println!("{:?} {}", pier::noted(), pier::count_on_thread(2));
    println!("{:?} {:?}", on_threads(), berths());
    [show_north, show_past_the_middle, show_south].map(|show| show());
    println!("{:?} {:?}", deeper(DEPTHS, 5), std::hint::black_box(&BUOY));
    println!("{} {}", side_of(if cfg!(is_after) { &STARBOARD } else { &PORT }), length_of_piers());
    show_what_is_new();
    println!("{:?}", LOG.lock().expect("one thread at a time"));
}

#[cfg(not(is_after))]
fn show_what_is_new() {}

#[cfg(is_after)]
fn show_what_is_new() {
    println!("{} {}", what_the_program_never_did(987_654_321), side_of(&ASTERN));
    let mut only_now = ONLY_NOW.lock().expect("one thread at a time");
    only_now.insert(4, "four".into());
    println!("{:?}", *only_now);
    #[cfg(not(target_os = "linux"))]
    {
        ALSO_NOW.with_borrow_mut(|all| all.extend([1, 2, 3]));
        let other = thread::spawn(|| {
            ALSO_NOW.with_borrow_mut(|all| all.push(9));
            WITH_A_TEXT.set("adrift");
            ALSO_NOW.with_borrow(|all| format!("{all:?} {}", WITH_A_TEXT.get()))
        });
        let other = other.join().expect("nothing broke");
        println!("{:?} {} {other}", ALSO_NOW.take(), WITH_A_TEXT.get());
    }
}

#[unsafe(no_mangle)]
extern "C" fn show() {
    show_all();
}

unsafe extern "C" {
    #[cfg_attr(target_vendor = "apple", link_name = "_mh_execute_header")]
    #[cfg_attr(not(target_vendor = "apple"), link_name = "__ehdr_start")]
    static START: u8;
}

fn main() {
    let Some(file) = std::env::args().nth(1) else {
        let entrance: extern "C" fn() = std::hint::black_box(show);
        return entrance();
    };
    if std::env::args().len() > 2 {
        show();
        println!("and now");
    }
    let bytes = std::fs::read(file).expect("the file of the patch");
    let patch = Patch::from_bytes(&bytes).expect("a patch");
    // SAFETY: the test made the patch for this program.
    let loaded = unsafe { patch.load(&raw const START) }.expect("a patch that runs");
    let (_, entry) = LOADED.get_or_init(|| loaded).entries().next().expect("a function");
    // SAFETY: the patch has a function that takes the place of `show`.
    unsafe { std::mem::transmute::<u64, extern "C" fn()>(entry)() };
}
