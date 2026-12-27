//! In which order memos and effects are made as new, and how much is asked for it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::counter;
use crate::runtime::BORROWS;
use crate::{Memo, Signal, batch, effect, memo, scope, signal};

struct Random(u32);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) as usize % end
    }
}

// A memo that adds two of those before it, or what an even first one says instead.
#[derive(Clone, Copy)]
struct Recipe {
    first: usize,
    second: usize,
    instead: usize,
}

impl Recipe {
    fn cook(self, value: impl Fn(usize) -> u32) -> u32 {
        let first = value(self.first);
        let other = if first.is_multiple_of(2) {
            self.instead
        } else {
            self.second
        };
        (first + value(other)) / 3
    }
}

#[derive(Clone, Copy)]
enum Source {
    Signal(Signal<u32>),
    Memo(Memo<u32>),
}

impl Source {
    fn get(self) -> u32 {
        match self {
            Self::Signal(signal) => signal.get(),
            Self::Memo(memo) => memo.get(),
        }
    }
}

const SIGNALS: usize = 5;
const MEMOS: usize = 14;

fn expected(signals: &[Signal<u32>], recipes: &[Recipe]) -> Vec<u32> {
    let mut values: Vec<u32> = signals.iter().map(|it| it.get_untracked()).collect();
    for recipe in recipes {
        values.push(recipe.cook(|at| values[at]));
    }
    values
}

#[test]
fn memos_of_memos_are_as_new_in_each_effect_and_run_once() {
    for seed in 0..60 {
        let mut random = Random(seed);
        let signals: Vec<_> = (0..SIGNALS)
            .map(|_| signal(random.below(9) as u32))
            .collect();
        let recipes: Vec<_> = (SIGNALS..SIGNALS + MEMOS)
            .map(|at| Recipe {
                first: random.below(at),
                second: random.below(at),
                instead: random.below(at),
            })
            .collect();
        let runs = Rc::new(RefCell::new(vec![0; MEMOS]));
        let seen = Rc::new(RefCell::new(vec![0; MEMOS]));
        let (screen, ()) = scope(|| {
            let mut sources: Vec<_> = signals.iter().copied().map(Source::Signal).collect();
            for (at, recipe) in recipes.iter().copied().enumerate() {
                let (before, runs) = (sources.clone(), Rc::clone(&runs));
                sources.push(Source::Memo(memo(move || {
                    runs.borrow_mut()[at] += 1;
                    recipe.cook(|at| before[at].get())
                })));
            }
            for (at, source) in sources.split_off(SIGNALS).into_iter().enumerate() {
                let seen = Rc::clone(&seen);
                let is_read = at.is_multiple_of(3);
                effect(move || {
                    let seen = Rc::clone(&seen);
                    let outer = if is_read { source.get() } else { 0 };
                    effect(move || {
                        let value = source.get();
                        assert!(!is_read || value == outer, "seed {seed}, {at}");
                        seen.borrow_mut()[at] = value;
                    });
                });
            }
        });
        for step in 0..40 {
            runs.borrow_mut().fill(0);
            batch(|| {
                for _ in 0..=random.below(3) {
                    signals[random.below(SIGNALS)].set(random.below(9) as u32);
                }
            });
            let values = expected(&signals, &recipes);
            assert_eq!(
                *seen.borrow(),
                values[SIGNALS..],
                "seed {seed}, step {step}"
            );
            let most = runs.borrow().iter().copied().max();
            assert!(most <= Some(1), "seed {seed}, step {step}: {most:?}");
        }
        screen.dispose();
    }
}

fn borrows_of(rows: usize) -> usize {
    let selected = signal(rows);
    let (list, ()) = scope(|| {
        for row in 0..rows {
            let is_selected = memo(move || selected.get() == row);
            effect(move || is_selected.get());
        }
    });
    let before = BORROWS.get();
    selected.set(rows + 1);
    let borrows = BORROWS.get() - before;
    list.dispose();
    borrows
}

#[test]
fn a_row_that_is_not_selected_borrows_the_graph_four_times() {
    let each = borrows_of(101) - borrows_of(100);
    assert_eq!(
        each, 4,
        "to read, to take the last answer and to put it back, to go on"
    );
}

#[test]
fn a_panic_in_a_memo_leaves_the_others_working() {
    let number = signal(0);
    let broken = memo(move || {
        assert_ne!(number.get(), 1, "one is too many");
        number.get()
    });
    let over = memo(move || broken.get());
    effect(move || {
        over.get();
    });
    let (runs, count) = counter();
    let half = memo(move || number.get() / 2);
    let halves = Rc::new(Cell::new(0));
    effect({
        let halves = Rc::clone(&halves);
        move || {
            halves.set(half.get());
            count();
        }
    });
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let ends = std::panic::catch_unwind(|| number.set(1));
    std::panic::set_hook(hook);
    assert!(ends.is_err());

    for (number_now, times) in [(4, 2), (5, 2), (6, 3)] {
        number.set(number_now);
        assert_eq!((halves.get(), runs.get()), (number_now / 2, times));
    }
}

#[test]
#[should_panic(expected = "two memos read each other")]
fn memos_in_a_circle_are_told_of() {
    let number = signal(10);
    let tens = memo(move || number.get() / 10);
    let slot = Rc::new(Cell::new(None::<Memo<i32>>));
    let left = memo({
        let slot = Rc::clone(&slot);
        move || tens.get() + slot.get().map_or(0, |right| right.get() / 100)
    });
    let right = memo(move || left.get() + 1);
    assert_eq!(right.get(), 2);
    slot.set(Some(right));
    number.set(20);
    assert_eq!([left.get(), right.get(), left.get()], [2, 3, 2]);
    number.set(21);
    right.get();
}
