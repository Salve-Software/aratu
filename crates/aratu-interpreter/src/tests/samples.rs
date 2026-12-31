//! Functions that are run by the processor and as data, and have to return the same.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::hash::{BuildHasherDefault, DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};
use std::thread;

type Seeded<K, V> = HashMap<K, V, BuildHasherDefault<DefaultHasher>>;

fn hash(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[inline(never)]
pub(super) fn numbers(seed: u64) -> u64 {
    let mut state = seed | 1;
    let mut sum = 0_u64;
    for index in 0..100_000_u64 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        if state.is_multiple_of(4) {
            sum = sum.wrapping_add(state >> 5);
        } else {
            sum ^= index;
        }
    }
    sum
}

#[inline(never)]
pub(super) fn sorting(seed: u64) -> u64 {
    let mut state = seed | 1;
    let mut all: Vec<u32> = (0..2_000)
        .map(|_| {
            state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
            (state >> 33) as u32
        })
        .collect();
    all.sort_unstable();
    hash(all)
}

struct Child {
    size: [f32; 2],
    grow: f32,
    is_hidden: bool,
    badge: Option<u32>,
}

#[inline(never)]
pub(super) fn rows(seed: u64) -> u64 {
    const WIDTH: f32 = 390.0;
    const GAP: f32 = 8.0;
    let child = |index: u32| {
        let part = seed.rotate_left(index % 60) >> 5;
        Child {
            size: [(part % 90) as f32, (part % 31) as f32 + 4.0],
            grow: (index % 3) as f32,
            is_hidden: index.is_multiple_of(13),
            badge: index.is_multiple_of(5).then_some(index),
        }
    };
    let children: Vec<Child> = (0..400).map(child).collect();
    let mut places = Vec::new();
    let mut top = 0.0;
    for row in children.chunks(7) {
        let shown = || row.iter().filter(|child| !child.is_hidden);
        let taken: f32 = shown().map(|child| child.size[0] + GAP).sum();
        let grow: f32 = shown().map(|child| child.grow).sum();
        let left = (WIDTH - taken).max(0.0);
        let (mut x, mut tallest) = (0.0, 0.0_f32);
        for child in shown() {
            let [width, height] = child.size;
            let width = width
                + if grow > 0.0 {
                    left * child.grow / grow
                } else {
                    0.0
                };
            places.push([x, top, width, height].map(f32::to_bits));
            x += width + GAP;
            tallest = tallest.max(height + if child.badge.is_some() { 12.0 } else { 0.0 });
        }
        top += tallest;
    }
    hash(places)
}

#[inline(never)]
pub(super) fn texts(seed: u64) -> u64 {
    let mut lines: Vec<String> = (0..200_u64)
        .map(|index| {
            let number = seed
                .wrapping_mul(index.wrapping_add(7))
                .rotate_left(index as u32 % 64);
            let float = number as f64 / 1e7;
            format!(
                "{index:>4} {number:#x} {float:.3} {float:e} {:?}",
                char::from_u32(number as u32 % 0x5000)
            )
        })
        .collect();
    lines.sort_by(|a, b| b[5..].cmp(&a[5..]));
    lines.retain(|line| !line.contains("77"));
    let mut all = String::new();
    for line in &lines {
        let _ = write!(all, "{}|", line.trim().to_uppercase().replace('E', "é"));
    }
    let parsed: f64 = lines
        .iter()
        .filter_map(|line| line.split(' ').nth(3)?.parse::<f64>().ok())
        .sum();
    hash((all, parsed.to_bits()))
}

#[inline(never)]
fn with_a_harbor(name: u64, tell: fn(u64) -> u64) -> u64 {
    let harbor = [name, name + 1];
    tell(harbor[(name % 2) as usize]) + harbor[0]
}

#[inline(never)]
pub(super) fn through_a_harbor(name: u64, tell: fn(u64) -> u64) -> u64 {
    let first = with_a_harbor(name, tell);
    first ^ with_a_harbor(first, tell)
}

#[inline(never)]
pub(super) fn maps(seed: u64) -> u64 {
    let mut known: Seeded<u64, Vec<u32>> = Seeded::default();
    let mut ordered = BTreeMap::new();
    for index in 0..3_000_u64 {
        let key = index.wrapping_mul(seed | 1) % 257;
        known.entry(key).or_default().push(index as u32);
        *ordered.entry(key.reverse_bits()).or_insert(0_u64) += index;
        if index % 11 == 0 {
            ordered.remove(&(key.reverse_bits() ^ 1));
            known.remove(&(key / 2));
        }
    }
    let mut lengths: Vec<_> = known
        .into_iter()
        .map(|(key, all)| (key, all.len(), all.last().copied()))
        .collect();
    lengths.sort_unstable();
    hash((lengths, ordered))
}

#[inline(never)]
pub(super) fn floats(seed: u64) -> u64 {
    let of = |index: usize| ((seed >> (index % 48)) & 0xff) as f32 / 17.0 - 3.0;
    let a: [[f32; 8]; 8] =
        std::array::from_fn(|row| std::array::from_fn(|column| of(row * 8 + column)));
    let mut b = a;
    for _ in 0..10 {
        let next = std::array::from_fn(|row| {
            std::array::from_fn(|column| {
                (0..8)
                    .map(|at| b[row][at] * a[at][column])
                    .sum::<f32>()
                    .sin()
            })
        });
        b = next;
    }
    let mut doubles: Vec<f64> = b
        .iter()
        .flatten()
        .map(|value| f64::from(*value).powi(3).sqrt())
        .collect();
    doubles.sort_by(f64::total_cmp);
    let least = doubles.iter().copied().fold(f64::INFINITY, f64::min);
    let whole: i64 = doubles
        .iter()
        .map(|value| (value * 1e6) as i64 + value.round() as i64)
        .sum();
    let bits: Vec<u32> = b.iter().flatten().map(|value| value.to_bits()).collect();
    hash((bits, least.to_bits(), whole))
}

trait Shape {
    fn area(&self) -> f64;
    fn grow(&mut self, by: f64) -> Option<Box<dyn Shape>>;
}

struct Circle(f64);
struct Group(Vec<Box<dyn Shape>>, String);

impl Shape for Circle {
    fn area(&self) -> f64 {
        self.0 * self.0 * std::f64::consts::PI
    }

    fn grow(&mut self, by: f64) -> Option<Box<dyn Shape>> {
        self.0 += by;
        (self.0 > 9.0).then(|| Box::new(Self(1.0)) as Box<dyn Shape>)
    }
}

impl Shape for Group {
    fn area(&self) -> f64 {
        self.0.iter().map(|shape| shape.area()).sum::<f64>() + self.1.len() as f64
    }

    fn grow(&mut self, by: f64) -> Option<Box<dyn Shape>> {
        let new: Vec<_> = self
            .0
            .iter_mut()
            .filter_map(|shape| shape.grow(by))
            .collect();
        self.1.push('g');
        self.0.extend(new);
        None
    }
}

#[inline(never)]
pub(super) fn shapes(seed: u64) -> u64 {
    let inner = Group(
        vec![Box::new(Circle(8.0)), Box::new(Circle(0.5))],
        "inner".into(),
    );
    let mut all = Group(
        vec![Box::new(inner), Box::new(Circle((seed % 5) as f64))],
        String::new(),
    );
    let steps: Vec<Box<dyn Fn(f64) -> f64>> = vec![
        Box::new(|by| by / 2.0),
        Box::new(move |by| by + (seed % 3) as f64),
    ];
    for step in 0..40 {
        all.grow(steps[step % 2](step as f64 / 10.0));
    }
    all.area().to_bits()
}

#[inline(never)]
fn depth(left: u32, seed: u64) -> u128 {
    if left < 2 {
        return u128::from(seed) << 40 | u128::from(left);
    }
    depth(left - 1, seed.rotate_left(3))
        .wrapping_mul(3)
        .wrapping_add(depth(left - 2, !seed))
}

#[inline(never)]
pub(super) fn recursion(seed: u64) -> u64 {
    let value = depth(16, seed);
    hash((
        value,
        value / 1_000_007,
        (value as i128 >> 9) % 977,
        value.leading_zeros(),
    ))
}

#[derive(Clone, Copy, Hash)]
struct Large([u64; 9], u8);

#[inline(never)]
#[expect(clippy::too_many_arguments, reason = "some of them go on the stack")]
fn many(
    a: u8,
    b: i16,
    c: u32,
    d: u64,
    e: bool,
    f: i64,
    g: u128,
    h: u8,
    i: u16,
    j: i32,
    k: u64,
    large: Large,
) -> Large {
    let sum = u64::from(a)
        ^ b as u64
        ^ u64::from(c)
        ^ d
        ^ u64::from(e)
        ^ f as u64
        ^ g as u64
        ^ (g >> 64) as u64;
    let more = (u64::from(h) + u64::from(i))
        .wrapping_add(j as u64)
        .wrapping_add(k);
    Large(
        large
            .0
            .map(|part| part.wrapping_mul(sum).wrapping_add(more)),
        large.1.wrapping_add(h),
    )
}

#[inline(never)]
#[expect(clippy::too_many_arguments, reason = "some of them go on the stack")]
fn many_floats(
    all: [f32; 5],
    a: f64,
    b: f32,
    c: f64,
    d: f32,
    e: f64,
    f: f32,
    g: f64,
    h: f32,
    i: f64,
    j: f64,
) -> (f64, f32, u8) {
    let sum = a - f64::from(b) * c + f64::from(d) / e - f64::from(f) + g * f64::from(h) - i + j;
    (sum, all.iter().sum::<f32>() * h, (sum as i32 % 100) as u8)
}

#[inline(never)]
pub(super) fn arguments(seed: u64) -> u64 {
    let part = |shift: u32| seed.rotate_right(shift);
    let large = Large(
        std::array::from_fn(|index| part(index as u32 * 7)),
        seed as u8,
    );
    let result = many(
        part(1) as u8,
        part(2) as i16,
        part(3) as u32,
        part(4),
        seed.is_multiple_of(2),
        part(5) as i64,
        u128::from(seed) << 33,
        part(6) as u8,
        part(7) as u16,
        part(8) as i32,
        part(9),
        large,
    );
    let float = |shift: u32| (part(shift) % 1000) as f64 / 8.0 + 0.5;
    let single = |shift: u32| float(shift) as f32;
    let (sum, product, small) = many_floats(
        [single(1), single(2), single(3), single(4), single(5)],
        float(6),
        single(7),
        float(8),
        single(9),
        float(10),
        single(11),
        float(12),
        single(13),
        float(14),
        float(15),
    );
    hash((result, sum.to_bits(), product.to_bits(), small))
}

static SHARED: AtomicU64 = AtomicU64::new(0);
static LIST: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static LAST: RwLock<u64> = RwLock::new(0);

thread_local! {
    static OWN: AtomicU32 = const { AtomicU32::new(0) };
}

#[inline(never)]
pub(super) fn threads(seed: u64) -> u64 {
    SHARED.store(0, Ordering::SeqCst);
    LIST.lock().expect("nothing broke").clear();
    thread::scope(|scope| {
        for number in 0..4_u64 {
            scope.spawn(move || {
                for step in 0..500 {
                    SHARED.fetch_add(seed % 7 + step, Ordering::Relaxed);
                    SHARED.fetch_xor(1 << 40, Ordering::AcqRel);
                    OWN.with(|own| own.fetch_add(1, Ordering::Relaxed));
                    if step % 100 == 0 {
                        LIST.lock()
                            .expect("nothing broke")
                            .push(number * 1000 + step);
                    }
                }
                *LAST.write().expect("nothing broke") =
                    OWN.with(|own| own.load(Ordering::Relaxed)).into();
            });
        }
    });
    let mut list = LIST.lock().expect("nothing broke").clone();
    list.sort_unstable();
    hash((
        SHARED.load(Ordering::SeqCst),
        list,
        *LAST.read().expect("nothing broke"),
    ))
}

#[inline(never)]
pub(super) fn through_another(left: u64, another: fn(u64) -> u64) -> u64 {
    if left == 0 {
        return 1;
    }
    let below = another(left - 1);
    below.wrapping_mul(31).wrapping_add(left)
}
