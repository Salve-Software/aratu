//! Fine-grained signals: when a value changes, only what read that value runs again.

mod runtime;

use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::rc::Rc;

use runtime::{Computed, Kind, NodeId, Value};

/// An observable value; copying the handle does not copy the value.
pub struct Signal<T> {
    id: NodeId,
    marker: PhantomData<fn() -> T>,
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Signal<T> {}

/// Two handles are equal when they are the same signal, whatever it holds.
impl<T> PartialEq for Signal<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T> Eq for Signal<T> {}

impl<T> Hash for Signal<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

pub fn signal<T: 'static>(value: T) -> Signal<T> {
    Signal {
        id: runtime::create(Kind::Signal, Some(Rc::new(value)), None),
        marker: PhantomData,
    }
}

impl<T: 'static> Signal<T> {
    pub fn get(self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    pub fn get_untracked(self) -> T
    where
        T: Clone,
    {
        self.with_untracked(T::clone)
    }

    pub fn with<R>(self, f: impl FnOnce(&T) -> R) -> R {
        f(&typed::<T>(self.id, true))
    }

    pub fn with_untracked<R>(self, f: impl FnOnce(&T) -> R) -> R {
        f(&typed::<T>(self.id, false))
    }

    /// Notifies dependents only if the value differs from the current one.
    pub fn set(self, value: T)
    where
        T: PartialEq,
    {
        let mut current = typed_taken::<T>(self.id);
        if *current == value {
            return runtime::put(self.id, current);
        }
        match Rc::get_mut(&mut current) {
            Some(slot) => {
                *slot = value;
                runtime::write(self.id, current);
            }
            None => runtime::write(self.id, Rc::new(value)),
        }
    }

    /// Changes the value in place and always notifies dependents.
    pub fn update(self, f: impl FnOnce(&mut T)) {
        let mut value = typed_taken::<T>(self.id);
        let slot = Rc::get_mut(&mut value)
            .unwrap_or_else(|| panic!("signal updated while it is being read"));
        f(slot);
        runtime::write(self.id, value);
    }

    pub fn is_alive(self) -> bool {
        runtime::is_alive(self.id)
    }

    /// Changes the value without telling what reads it.
    pub fn set_unseen(self, value: T) {
        if let Some(mut held) = runtime::take(self.id) {
            match Rc::get_mut(&mut held).and_then(|held| held.downcast_mut()) {
                Some(place) => *place = value,
                None => held = Rc::new(value),
            }
            runtime::put(self.id, held);
        }
    }

    /// The effects that read the signal, or `None` when something else does, as a memo.
    pub fn readers(self) -> Option<Vec<Effect>> {
        let readers = runtime::effects_reading(self.id)?;
        Some(readers.into_iter().map(|id| Effect { id }).collect())
    }
}

/// A derived value, recomputed only when what it read has changed.
pub struct Memo<T> {
    id: NodeId,
    marker: PhantomData<fn() -> T>,
}

impl<T> Clone for Memo<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Memo<T> {}

pub fn memo<T: PartialEq + 'static>(mut f: impl FnMut() -> T + 'static) -> Memo<T> {
    let compute = Box::new(move |old: Option<Value>| {
        let new = f();
        let same = old
            .as_deref()
            .and_then(|old| old.downcast_ref::<T>())
            .is_some_and(|old| *old == new);
        Computed {
            value: Some(Rc::new(new)),
            changed: !same,
        }
    });
    Memo {
        id: runtime::create(Kind::Memo, None, Some(compute)),
        marker: PhantomData,
    }
}

impl<T: 'static> Memo<T> {
    pub fn get(self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    pub fn with<R>(self, f: impl FnOnce(&T) -> R) -> R {
        f(&typed::<T>(self.id, true))
    }

    pub fn with_untracked<R>(self, f: impl FnOnce(&T) -> R) -> R {
        f(&typed::<T>(self.id, false))
    }
}

/// Code that runs again whenever something it read changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    id: NodeId,
}

pub fn effect(mut f: impl FnMut() + 'static) -> Effect {
    let compute = Box::new(move |_| {
        f();
        Computed {
            value: None,
            changed: false,
        }
    });
    let id = runtime::create(Kind::Effect, None, Some(compute));
    runtime::run_now(id);
    Effect { id }
}

impl Effect {
    pub fn dispose(self) {
        runtime::dispose(self.id);
    }
}

/// Owner of everything created inside it; disposing it disposes signals, memos and effects.
#[derive(Clone, Copy)]
pub struct Scope {
    id: NodeId,
}

pub fn scope<R>(f: impl FnOnce() -> R) -> (Scope, R) {
    let id = runtime::create(Kind::Scope, None, None);
    let result = runtime::scoped(id, f);
    (Scope { id }, result)
}

impl Scope {
    pub fn run<R>(self, f: impl FnOnce() -> R) -> R {
        runtime::scoped(self.id, f)
    }

    pub fn dispose(self) {
        runtime::dispose(self.id);
    }

    /// Has the effects and memos in the scope, but for the ones `kept`, never run again; what they
    /// made and the signals stay as they are until it is disposed of.
    pub fn still(self, kept: &[Effect]) {
        let kept: Vec<NodeId> = kept.iter().map(|effect| effect.id).collect();
        runtime::still(self.id, &kept);
    }
}

/// The scope or the effect that what is created here goes with, to create more in it later.
pub fn owner() -> Option<Scope> {
    runtime::owner().map(|id| Scope { id })
}

/// Runs `f` when the current effect or scope is rerun or disposed.
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    runtime::on_cleanup(f);
}

/// Makes `value` what `context` finds here and in every scope and effect inside this one.
pub fn provide<T: 'static>(value: T) {
    runtime::provide(value);
}

/// The value of this type provided nearest to here, going out from scope to scope.
pub fn context<T: 'static>() -> Option<Rc<T>> {
    runtime::context()
}

/// Groups several writes: the effects run once, at the end.
pub fn batch<R>(f: impl FnOnce() -> R) -> R {
    runtime::batch(f)
}

/// Reads signals without creating a dependency.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    runtime::untrack(f)
}

/// Runs `f` outside the current scope: what it creates has no owner, and lasts until disposed.
pub fn unowned<R>(f: impl FnOnce() -> R) -> R {
    runtime::unowned(f)
}

fn typed<T: 'static>(id: NodeId, tracked: bool) -> Rc<T> {
    downcast(runtime::read(id, tracked))
}

fn typed_taken<T: 'static>(id: NodeId) -> Rc<T> {
    downcast(runtime::take(id))
}

fn downcast<T: 'static>(value: Option<Value>) -> Rc<T> {
    value
        .expect("signal used after its scope was disposed")
        .downcast::<T>()
        .unwrap_or_else(|_| panic!("signal holds a value of another type"))
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    fn counter() -> (Rc<Cell<u32>>, impl Fn() + Clone) {
        let count = Rc::new(Cell::new(0));
        let bump = {
            let count = count.clone();
            move || count.set(count.get() + 1)
        };
        (count, bump)
    }

    #[test]
    fn what_is_created_later_in_an_owner_goes_with_it() {
        assert!(owner().is_none());
        let (scope, kept) = scope(|| owner().expect("the scope"));
        let made = kept.run(|| signal(1));
        assert!(made.is_alive());
        scope.dispose();
        assert!(!made.is_alive());

        let kept = Rc::new(Cell::new(None));
        let (again, kept_by_effect) = (signal(0), Rc::clone(&kept));
        effect(move || {
            again.get();
            kept_by_effect.set(owner());
        });
        let made = kept.get().expect("the effect").run(|| signal(2));
        again.set(1);
        assert!(!made.is_alive(), "it went as the effect ran again");
    }

    #[test]
    fn a_scope_that_was_stilled_stays_as_it_was_but_for_what_was_kept() {
        let (told, moved) = (signal(1), signal(1));
        let (runs, bump) = counter();
        let (kept_runs, kept_bump) = counter();
        let (cleaned, clean) = counter();
        let (scope, (kept, own, doubled)) = scope(|| {
            on_cleanup(clean);
            let doubled = memo(move || told.get() * 2);
            effect(move || {
                doubled.get();
                bump();
                let bump = bump.clone();
                effect(move || {
                    told.get();
                    bump();
                });
            });
            let kept = effect(move || {
                moved.get();
                kept_bump();
            });
            (kept, signal(7), doubled)
        });
        assert_eq!((runs.get(), kept_runs.get()), (2, 1));
        batch(|| {
            told.set(5);
            scope.still(&[kept]);
        });
        moved.set(2);
        assert_eq!((runs.get(), kept_runs.get()), (2, 2), "even if it was due");
        assert_eq!((doubled.get(), own.get()), (2, 7));
        assert_eq!(cleaned.get(), 0);
        scope.dispose();
        assert_eq!(cleaned.get(), 1);
        assert!(!own.is_alive());
    }

    #[test]
    fn an_effect_runs_once_and_again_when_what_it_read_changes() {
        let a = signal(1);
        let b = signal(10);
        let seen = Rc::new(Cell::new(0));
        let (runs, bump) = counter();
        effect({
            let seen = seen.clone();
            move || {
                seen.set(a.get());
                bump();
            }
        });
        assert_eq!((runs.get(), seen.get()), (1, 1));

        a.set(2);
        assert_eq!((runs.get(), seen.get()), (2, 2));

        b.set(11);
        assert_eq!(runs.get(), 2, "it never read b");
    }

    #[test]
    fn setting_the_same_value_notifies_nobody() {
        let a = signal(5);
        let (runs, bump) = counter();
        effect(move || {
            a.get();
            bump();
        });

        a.set(5);
        assert_eq!(runs.get(), 1);

        a.update(|value| *value += 0);
        assert_eq!(runs.get(), 2, "update always notifies");
    }

    #[test]
    fn a_memo_is_computed_lazily_and_cached() {
        let a = signal(2);
        let (computes, bump) = counter();
        let doubled = memo(move || {
            bump();
            a.get() * 2
        });
        assert_eq!(computes.get(), 0, "nobody asked yet");

        assert_eq!(doubled.get(), 4);
        assert_eq!(doubled.get(), 4);
        assert_eq!(computes.get(), 1);

        a.set(3);
        assert_eq!(computes.get(), 1, "still nobody asked");
        assert_eq!(doubled.get(), 6);
        assert_eq!(computes.get(), 2);
    }

    #[test]
    fn an_effect_skips_a_memo_whose_value_did_not_change() {
        let a = signal(1);
        let parity = memo(move || a.get() % 2);
        let (runs, bump) = counter();
        effect(move || {
            parity.get();
            bump();
        });
        assert_eq!(runs.get(), 1);

        a.set(3);
        assert_eq!(runs.get(), 1, "still odd");

        a.set(4);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn a_diamond_runs_its_effect_once_with_consistent_values() {
        let a = signal(1);
        let left = memo(move || a.get() + 1);
        let right = memo(move || a.get() * 10);
        let seen = Rc::new(RefCell::new(Vec::new()));
        effect({
            let seen = seen.clone();
            move || seen.borrow_mut().push((left.get(), right.get()))
        });

        a.set(2);

        assert_eq!(*seen.borrow(), [(2, 10), (3, 20)]);
    }

    #[test]
    fn dependencies_follow_the_branch_that_actually_ran() {
        let use_a = signal(true);
        let a = signal(1);
        let b = signal(100);
        let (runs, bump) = counter();
        effect(move || {
            if use_a.get() {
                a.get()
            } else {
                b.get()
            };
            bump();
        });

        b.set(101);
        assert_eq!(runs.get(), 1, "b is not read while use_a holds");

        use_a.set(false);
        assert_eq!(runs.get(), 2);

        a.set(2);
        assert_eq!(runs.get(), 2, "a is no longer read");

        b.set(102);
        assert_eq!(runs.get(), 3);
    }

    #[test]
    fn a_batch_runs_each_effect_once() {
        let a = signal(1);
        let b = signal(2);
        let sum = Rc::new(Cell::new(0));
        let (runs, bump) = counter();
        effect({
            let sum = sum.clone();
            move || {
                sum.set(a.get() + b.get());
                bump();
            }
        });

        batch(|| {
            a.set(10);
            b.set(20);
            assert_eq!(runs.get(), 1, "nothing runs inside the batch");
        });

        assert_eq!((runs.get(), sum.get()), (2, 30));
    }

    #[test]
    fn untracked_reads_create_no_dependency() {
        let a = signal(1);
        let (runs, bump) = counter();
        effect(move || {
            untrack(|| a.get());
            a.get_untracked();
            bump();
        });

        a.set(2);
        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn disposing_a_scope_stops_its_effects_and_runs_cleanups() {
        let a = signal(1);
        let (runs, bump) = counter();
        let (cleaned, mark_cleaned) = counter();
        let (owner, inner) = scope(|| {
            on_cleanup(mark_cleaned);
            effect(move || {
                a.get();
                bump();
            });
            signal(7)
        });
        assert!(inner.is_alive());

        owner.dispose();
        a.set(2);

        assert_eq!(runs.get(), 1);
        assert_eq!(cleaned.get(), 1);
        assert!(!inner.is_alive());
        assert!(a.is_alive(), "a was created outside the scope");
    }

    #[test]
    fn rerunning_an_effect_disposes_what_its_last_run_created() {
        let outer = signal(0);
        let inner = signal(0);
        let (inner_runs, bump_inner) = counter();
        let (cleaned, mark_cleaned) = counter();
        effect(move || {
            outer.get();
            on_cleanup(mark_cleaned.clone());
            let bump_inner = bump_inner.clone();
            effect(move || {
                inner.get();
                bump_inner();
            });
        });
        assert_eq!(inner_runs.get(), 1);

        outer.set(1);
        assert_eq!(cleaned.get(), 1);
        assert_eq!(inner_runs.get(), 2, "a fresh inner effect ran");

        inner.set(1);
        assert_eq!(inner_runs.get(), 3, "only the live inner effect reruns");
    }

    #[test]
    fn what_is_created_unowned_outlives_the_effect_that_created_it() {
        let trigger = signal(0);
        let kept = Rc::new(Cell::new(None));
        let creator = {
            let kept = Rc::clone(&kept);
            effect(move || {
                trigger.get();
                if kept.get().is_none() {
                    kept.set(Some(unowned(|| signal(7))));
                }
            })
        };
        let kept: Signal<i32> = kept.get().expect("the effect ran");

        trigger.set(1);
        assert_eq!(kept.get(), 7, "the rerun left it alone");

        creator.dispose();
        assert_eq!(kept.get(), 7, "and so did disposing the effect");
    }

    #[test]
    fn a_disposed_effect_never_runs_again() {
        let a = signal(1);
        let (runs, bump) = counter();
        let watcher = effect(move || {
            a.get();
            bump();
        });

        watcher.dispose();
        a.set(2);

        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn writing_a_signal_keeps_its_allocation() {
        let a = signal(1_u64);
        let address =
            |signal: Signal<u64>| signal.with_untracked(|value| std::ptr::from_ref(value) as usize);
        let before = address(a);

        a.set(2);
        a.update(|value| *value += 1);

        assert_eq!(a.get(), 3);
        assert_eq!(address(a), before);
    }

    #[test]
    fn a_signal_can_be_set_while_it_is_being_read() {
        let a = signal(1);
        let (runs, bump) = counter();
        effect(move || {
            a.get();
            bump();
        });

        a.with_untracked(|value| a.set(*value + 1));
        a.with_untracked(|value| a.set(*value));

        assert_eq!(a.get(), 2);
        assert_eq!(runs.get(), 2, "the second set changed nothing");
    }

    #[test]
    fn rerunning_with_the_same_reads_keeps_the_same_links() {
        let inputs: Vec<Signal<u32>> = (0..100).map(signal).collect();
        let total = memo({
            let inputs = inputs.clone();
            move || inputs.iter().map(|input| input.get()).sum::<u32>()
        });
        assert_eq!(total.get(), 4950);
        assert_eq!(runtime::links(), (100, 100));

        for (round, input) in inputs.iter().enumerate().skip(1).take(10) {
            input.set(1000);
            let replaced: u32 = (1..=round as u32).sum();
            assert_eq!(total.get(), 4950 + round as u32 * 1000 - replaced);
        }

        assert_eq!(runtime::links(), (100, 100), "no link was dropped or added");
    }

    #[test]
    fn reading_the_same_signal_again_adds_no_link() {
        let a = signal(2);
        let twice = memo(move || a.get() + a.get());

        assert_eq!(twice.get(), 4);
        assert_eq!(runtime::links(), (1, 1));

        a.set(5);
        assert_eq!(twice.get(), 10);
        assert_eq!(runtime::links(), (1, 1));
    }

    #[test]
    fn a_dependency_that_is_no_longer_read_gives_its_link_back() {
        let wide = signal(true);
        let inputs: Vec<Signal<u32>> = (0..10).map(signal).collect();
        let total = memo({
            let inputs = inputs.clone();
            move || {
                let take = if wide.get() { 10 } else { 3 };
                inputs
                    .iter()
                    .take(take)
                    .map(|input| input.get())
                    .sum::<u32>()
            }
        });
        assert_eq!(total.get(), 45);
        assert_eq!(runtime::links(), (11, 11));

        wide.set(false);
        assert_eq!(total.get(), 3);
        assert_eq!(runtime::links(), (4, 11));

        wide.set(true);
        assert_eq!(total.get(), 45);
        assert_eq!(runtime::links(), (11, 11), "the freed links were reused");
    }

    #[test]
    fn disposing_one_observer_leaves_its_neighbours_subscribed() {
        let a = signal(0);
        let (runs, bump) = counter();
        let watchers: Vec<Effect> = (0..5)
            .map(|_| {
                let bump = bump.clone();
                effect(move || {
                    a.get();
                    bump();
                })
            })
            .collect();
        assert_eq!(runs.get(), 5);

        watchers[2].dispose();
        a.set(1);
        assert_eq!(runs.get(), 9);

        watchers[0].dispose();
        watchers[4].dispose();
        a.set(2);
        assert_eq!(runs.get(), 11);
        assert_eq!(runtime::links().0, 2);
    }

    #[test]
    fn effects_keep_running_in_the_order_they_were_created() {
        let a = signal(0);
        let order = Rc::new(RefCell::new(Vec::new()));
        for name in ["first", "second", "third"] {
            let order = order.clone();
            effect(move || {
                a.get();
                order.borrow_mut().push(name);
            });
        }

        for round in 1..=2 {
            order.borrow_mut().clear();
            a.set(round);
            assert_eq!(*order.borrow(), ["first", "second", "third"]);
        }
    }

    #[test]
    fn values_stay_current_while_dependencies_keep_changing() {
        let inputs: Vec<Signal<u32>> = (0..8).map(signal).collect();
        let mask = signal(0b1010_1010_u32);
        let chosen = move |mask: u32| (0..8).filter(move |bit| mask >> bit & 1 == 1);
        let total = memo({
            let inputs = inputs.clone();
            move || chosen(mask.get()).map(|bit| inputs[bit].get()).sum::<u32>()
        });
        let parity = memo(move || total.get() % 2);
        let seen = Rc::new(Cell::new((0, 0)));
        effect({
            let seen = seen.clone();
            move || seen.set((total.get(), parity.get()))
        });

        let mut seed = 1_u32;
        for _ in 0..5000 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let pick = (seed >> 16) as usize;
            match pick % 4 {
                0 => mask.set(seed >> 8 & 0xff),
                1 => batch(|| {
                    inputs[pick % 8].set(seed >> 20);
                    inputs[(pick >> 3) % 8].set(seed >> 12 & 0xff);
                }),
                _ => inputs[pick % 8].set(seed >> 20),
            }
            let expected: u32 = chosen(mask.get_untracked())
                .map(|bit| inputs[bit].get_untracked())
                .sum();
            assert_eq!(seen.get(), (expected, expected % 2));
        }
        let live = chosen(mask.get_untracked()).count() + 4;
        assert_eq!(runtime::links().0, live, "one link per dependency in use");
    }

    #[test]
    fn a_freed_slot_does_not_resurrect_an_old_handle() {
        let (owner, old) = scope(|| signal(1));
        owner.dispose();
        let new = signal(2);

        assert!(!old.is_alive());
        assert_eq!(new.get(), 2);
    }

    #[derive(Debug, PartialEq)]
    struct Theme(&'static str);

    #[test]
    fn a_context_is_found_from_every_scope_inside() {
        let (outer, ()) = scope(|| provide(Theme("dark")));
        let seen = Rc::new(RefCell::new(Vec::new()));
        let trigger = signal(0);
        let sink = Rc::clone(&seen);

        outer.run(|| {
            let (_, ()) = scope(|| {
                effect(move || {
                    trigger.get();
                    sink.borrow_mut().push(context::<Theme>());
                });
            });
        });
        trigger.set(1);

        let dark = Some(Rc::new(Theme("dark")));
        assert_eq!(*seen.borrow(), [dark.clone(), dark], "also when it reruns");
        assert_eq!(context::<Theme>(), None, "not outside");
        assert_eq!(outer.run(context::<String>), None, "nor of another type");
    }

    #[test]
    fn an_inner_context_hides_the_outer_one_until_its_scope_ends() {
        let (outer, inner) = scope(|| {
            provide(Theme("light"));
            scope(|| {
                provide(Theme("dark"));
                provide(Theme("darker"));
            })
            .0
        });
        let name = |scope: Scope| scope.run(context::<Theme>).map(|theme| theme.0);
        assert_eq!(name(outer), Some("light"));
        assert_eq!(name(inner), Some("darker"), "the last one provided");

        inner.dispose();
        let next = outer.run(|| scope(|| {}).0);
        assert_eq!(name(next), Some("light"), "whatever slot it took");
    }

    #[test]
    fn an_effect_provides_again_each_time_it_runs() {
        let which = signal(1_u32);
        let found = Rc::new(Cell::new(None));
        let sink = Rc::clone(&found);
        effect(move || {
            let which = which.get();
            if which < 3 {
                provide(which);
            }
            sink.set(context::<u32>().map(|found| *found));
        });
        assert_eq!(found.get(), Some(1));
        which.set(2);
        assert_eq!(found.get(), Some(2));
        which.set(3);
        assert_eq!(found.get(), None, "nothing kept from the last run");
    }

    #[test]
    fn a_signal_names_the_effects_that_read_it_and_not_through_a_memo() {
        let source = signal(1);
        let (seen, bump) = counter();
        assert_eq!(source.readers(), Some(Vec::new()));

        let first = effect(move || {
            source.get();
            bump();
        });
        let second = effect(move || {
            source.get();
        });
        assert_eq!(source.readers(), Some(vec![first, second]));

        source.set_unseen(5);
        assert_eq!((source.get(), seen.get()), (5, 1), "changed, and untold");
        first.dispose();
        assert_eq!(source.readers(), Some(vec![second]));

        let doubled = memo(move || source.get() * 2);
        assert_eq!(doubled.get(), 10);
        assert_eq!(source.readers(), None);
    }
}
