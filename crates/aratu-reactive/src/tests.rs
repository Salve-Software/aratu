#[cfg(feature = "hosted")]
mod apps;
mod owners;
mod settling;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::{
    Effect, Memo, Scope, Signal, batch, effect, memo, owner, provide, runtime, scope, signal,
    untrack,
};

fn counter() -> (Rc<Cell<u32>>, impl Fn() + Clone) {
    let count = Rc::new(Cell::new(0));
    let bump = {
        let count = count.clone();
        move || count.set(count.get() + 1)
    };
    (count, bump)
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

// To call it is ambiguous, and does not compile, once the type can be sent.
trait IsNotSent<Kind> {
    fn is_not_sent() {}
}

struct Sent;

impl<T> IsNotSent<()> for T {}
impl<T: Send> IsNotSent<Sent> for T {}

#[test]
fn nothing_of_a_thread_is_sent_to_another() {
    <Signal<i32> as IsNotSent<_>>::is_not_sent();
    <Memo<i32> as IsNotSent<_>>::is_not_sent();
    <Effect as IsNotSent<_>>::is_not_sent();
    <Scope as IsNotSent<_>>::is_not_sent();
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
fn an_update_that_may_change_nothing_says_whether_it_did() {
    let names = signal(vec!["Ana"]);
    let (runs, bump) = counter();
    effect(move || {
        names.with(Vec::len);
        bump();
    });
    let add = |name| {
        names.maybe_update(|names| {
            let is_new = !names.contains(&name);
            names.extend(is_new.then_some(name));
            is_new
        });
    };
    add("Ana");
    assert_eq!(runs.get(), 1);
    add("Rui");
    assert_eq!((runs.get(), names.get()), (2, vec!["Ana", "Rui"]));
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
fn a_memo_that_reads_itself_sees_its_last_value() {
    let number = signal(1);
    let own = Rc::new(Cell::new(None::<Memo<i32>>));
    let slot = Rc::clone(&own);
    let sum = memo(move || number.get() + slot.get().map_or(0, Memo::get));
    assert_eq!(sum.get(), 1);
    own.set(Some(sum));
    number.set(5);
    assert_eq!([sum.get(), sum.get()], [6, 6], "it does not wake itself");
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
fn dropping_a_value_can_change_a_signal() {
    #[derive(PartialEq)]
    struct Guard(Signal<i32>, i32);
    impl Drop for Guard {
        fn drop(&mut self) {
            self.0.update(|dropped| *dropped += 1);
        }
    }
    let dropped = signal(0);
    let number = signal(0);
    let (screen, ()) = scope(|| {
        let guard = memo(move || Guard(dropped, number.get()));
        guard.with(|_| ());
        number.set(1);
        guard.with(|_| ());
        assert_eq!(dropped.get(), 1);
        signal(Guard(dropped, 2));
        provide(Guard(dropped, 3));
        let guard = Guard(dropped, 4);
        effect(move || {
            let _ = &guard;
        });
    });
    screen.dispose();
    assert_eq!(dropped.get(), 5);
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
fn a_panic_in_an_effect_leaves_the_others_working() {
    let (runs, count) = counter();
    let number = signal(0);
    effect(move || assert_ne!(number.get(), 1, "one is too many"));
    effect(move || {
        number.get();
        count();
    });
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let broken = std::panic::catch_unwind(|| number.set(1));
    std::panic::set_hook(hook);
    assert!(broken.is_err());
    assert!(owner().is_none(), "nothing is running");

    let other = signal(0);
    effect(move || {
        other.get();
    });
    let before = runtime::links().0;
    other.get();
    assert_eq!(runtime::links().0, before, "read by nobody");
    number.set(2);
    assert_eq!(runs.get(), 2);
}

#[test]
fn a_freed_slot_does_not_resurrect_an_old_handle() {
    let (owner, old) = scope(|| signal(1));
    owner.dispose();
    let new = signal(2);

    assert!(!old.is_alive());
    assert_eq!(new.get(), 2);
}

#[test]
fn an_effect_keeps_its_mark_until_it_is_disposed() {
    let source = signal(1);
    let read = move || {
        effect(move || {
            source.get();
        })
    };
    let (plain, marked) = (read(), read());
    marked.set_mark(7);
    source.set(2);
    let marks = || {
        let readers = source.readers().expect("no memo reads it").into_iter();
        readers.map(Effect::mark).collect::<Vec<_>>()
    };
    assert_eq!(marks(), [0, 7]);
    marked.dispose();
    let in_its_place = read();
    assert_eq!((marked.mark(), in_its_place.mark()), (0, 0));
    plain.dispose();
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

    source.set_untracked(5);
    assert_eq!((source.get(), seen.get()), (5, 1), "changed, and untold");
    first.dispose();
    assert_eq!(source.readers(), Some(vec![second]));
    assert_eq!(source.direct_readers(), (vec![second], false));

    let doubled = memo(move || source.get() * 2);
    assert_eq!(doubled.get(), 10);
    assert_eq!(source.readers(), None);
    assert_eq!(source.direct_readers(), (vec![second], true));
}

#[test]
fn an_effect_may_end_with_what_nobody_needs() {
    let count = signal(1);
    effect(move || count.get() == 1);
    effect(move || {
        if count.get() == 0 {
            return;
        }
        count.get_untracked();
    });
    fn takes<R: crate::Ignorable>(_: impl FnMut() -> R) {}
    takes(|| unreachable!("it is not called"));
}

#[test]
fn a_signal_of_a_list_changes_with_one_call() {
    let names = signal(vec!["Ana", "Rui", "Eva"]);
    let (runs, bump) = counter();
    effect(move || {
        names.with(Vec::len);
        bump();
    });
    names.push("Leo");
    names.move_item(3, 0);
    assert_eq!(names.get(), ["Leo", "Ana", "Rui", "Eva"]);
    names.retain(|name| *name != "Rui");
    assert_eq!((names.get(), runs.get()), (vec!["Leo", "Ana", "Eva"], 4));
    names.retain(|name| *name != "Rui");
    assert_eq!(runs.get(), 4, "nothing went");
    let is_open = signal(false);
    is_open.toggle();
    assert!(is_open.get());
}
