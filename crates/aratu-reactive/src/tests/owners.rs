//! What ends with what, and what runs as it does.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::counter;
use crate::{
    Effect, Scope, Signal, batch, context, effect, memo, on_cleanup, owner, provide, runtime,
    scope, signal, unowned,
};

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
fn a_scope_holds_what_was_made_in_it_and_in_what_it_made() {
    let outside = signal(0);
    let (outer, (own, inner, inside)) = scope(|| {
        let (inner, inside) = scope(|| signal(1));
        (signal(2), inner, inside)
    });
    assert!(outer.holds(own) && outer.holds(inside) && inner.holds(inside));
    assert!(!outer.holds(outside) && !inner.holds(own));
    inner.dispose();
    assert!(!outer.holds(inside) && !inner.holds(inside), "it is gone");
}

#[test]
fn a_change_to_a_signal_that_is_gone_does_nothing() {
    let (scope, made) = scope(|| signal(1));
    scope.dispose();
    made.set(2);
    made.set_untracked(2);
    made.update(|_| panic!("there is nothing to change"));
    assert!(!made.is_alive());
}

#[test]
#[should_panic(expected = "read after what made it was gone")]
fn a_signal_that_is_gone_is_not_read() {
    let (scope, made) = scope(|| signal(1));
    scope.dispose();
    made.get_untracked();
}

#[test]
#[should_panic(expected = "read inside of its own `update`")]
fn a_signal_is_not_read_while_it_changes() {
    let count = signal(1);
    count.update(|value| *value = count.get_untracked() + 1);
}

#[test]
#[should_panic(expected = "changed inside of its own `update`")]
fn a_signal_is_not_changed_while_it_changes() {
    let count = signal(1);
    count.update(|_| count.set(2));
}

#[test]
#[should_panic(expected = "changed inside of its own `with`")]
fn a_signal_is_not_changed_while_it_is_read() {
    let count = signal(1);
    count.with(|_| count.update(|value| *value += 1));
}

#[test]
fn a_scope_that_was_stilled_stays_as_it_was_but_for_what_was_kept() {
    let (source, other) = (signal(1), signal(1));
    let (runs, bump) = counter();
    let (kept_runs, kept_bump) = counter();
    let (cleaned, clean) = counter();
    let (scope, (kept, own, doubled)) = scope(|| {
        on_cleanup(clean);
        let doubled = memo(move || source.get() * 2);
        effect(move || {
            doubled.get();
            bump();
            let bump = bump.clone();
            effect(move || {
                source.get();
                bump();
            });
        });
        let kept = effect(move || {
            other.get();
            kept_bump();
        });
        (kept, signal(7), doubled)
    });
    assert_eq!((runs.get(), kept_runs.get()), (2, 1));
    batch(|| {
        source.set(5);
        scope.freeze(&[kept]);
    });
    other.set(2);
    assert_eq!((runs.get(), kept_runs.get()), (2, 2), "even if it was due");
    assert_eq!((doubled.get(), own.get()), (2, 7));
    assert_eq!(cleaned.get(), 0);
    scope.dispose();
    assert_eq!(cleaned.get(), 1);
    assert!(!own.is_alive());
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
fn a_cleanup_reads_the_values_that_end_with_it() {
    let read = Rc::new(RefCell::new(Vec::new()));
    let cleaned = Rc::clone(&read);
    let open = move |draft: i32| {
        let cleaned = Rc::clone(&cleaned);
        scope(move || {
            let draft = signal(draft);
            let double = memo(move || draft.get() * 2);
            on_cleanup(move || cleaned.borrow_mut().push((draft.get(), double.get())));
        })
    };
    let (screen, ()) = open(3);
    screen.dispose();
    let trigger = signal(4);
    effect(move || {
        open(trigger.get());
    });
    trigger.set(5);
    assert_eq!(*read.borrow(), [(3, 6), (4, 8)]);
}

#[test]
fn a_cleanup_wakes_only_the_effects_that_stay() {
    let closed = signal(0);
    let ((inside, bump_inside), (outside, bump_outside)) = (counter(), counter());
    effect(move || {
        closed.get();
        bump_outside();
    });
    let (screen, ()) = scope(|| {
        effect(move || {
            closed.get();
            bump_inside();
        });
        on_cleanup(move || closed.update(|closed| *closed += 1));
    });
    screen.dispose();
    assert_eq!((inside.get(), outside.get()), (1, 2));
}

#[test]
fn a_cleanup_computes_no_memo_that_only_ended_effects_read() {
    let closed = signal(0);
    let (computed, bump) = counter();
    let (screen, ()) = scope(|| {
        let double = memo(move || {
            bump();
            closed.get() * 2
        });
        effect(move || {
            double.get();
        });
        on_cleanup(move || closed.update(|closed| *closed += 1));
    });
    screen.dispose();
    assert_eq!(computed.get(), 1);
}

#[test]
fn an_effect_does_not_depend_on_what_its_cleanup_reads() {
    let (trigger, other) = (signal(0), signal(0));
    let (runs, bump) = counter();
    effect(move || {
        trigger.get();
        bump();
        on_cleanup(move || {
            other.get();
        });
    });
    trigger.set(1);
    other.set(1);
    assert_eq!(runs.get(), 2);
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
fn an_effect_disposed_while_it_runs_depends_on_nothing_more() {
    for disposes_from_inside in [false, true] {
        let (runs, count) = counter();
        let (first, second) = (signal(0), signal(0));
        let own = Rc::new(Cell::new(None::<Effect>));
        let slot = Rc::clone(&own);
        let outer = effect(move || {
            count();
            if first.get() == 1 {
                let me = slot.get().expect("the effect");
                if disposes_from_inside {
                    effect(move || me.dispose());
                } else {
                    me.dispose();
                }
            }
            second.get();
        });
        own.set(Some(outer));
        let before = runtime::links().0;
        first.set(1);
        second.set(1);
        first.set(2);
        assert_eq!(runs.get(), 2, "from inside: {disposes_from_inside}");
        assert_eq!(
            runtime::links().0,
            before - 2,
            "it gave its links back and took none"
        );
    }
}

#[test]
fn what_an_ended_effect_reads_as_it_is_dropped_is_not_read_by_the_next() {
    struct ReadsOnDrop(Signal<i32>);
    impl Drop for ReadsOnDrop {
        fn drop(&mut self) {
            self.0.get();
        }
    }
    let (runs, count) = counter();
    let (number, seen_on_drop) = (signal(0), signal(0));
    let own = Rc::new(Cell::new(None::<Effect>));
    let (slot, held) = (Rc::clone(&own), ReadsOnDrop(seen_on_drop));
    own.set(Some(effect(move || {
        let _held = &held;
        if number.get() == 1 {
            slot.get().expect("the effect").dispose();
        }
    })));
    effect(move || {
        number.get();
        count();
    });
    number.set(1);
    assert_eq!(runs.get(), 2);
    seen_on_drop.set(1);
    assert_eq!(runs.get(), 2);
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
fn a_scope_that_is_abandoned_ends_with_no_cleanup() {
    let (cleaned, runs) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let count = signal(0);
    let (one, inside) = scope(|| {
        let (cleaned, runs) = (Rc::clone(&cleaned), Rc::clone(&runs));
        on_cleanup(move || cleaned.set(cleaned.get() + 1));
        effect(move || {
            count.get();
            runs.set(runs.get() + 1);
        });
        signal(7)
    });
    one.abandon();
    count.set(1);
    assert_eq!((cleaned.get(), runs.get()), (0, 1));
    assert!(!inside.is_alive());
    assert_eq!(
        Rc::strong_count(&cleaned),
        1,
        "what was given to it is dropped"
    );
}
