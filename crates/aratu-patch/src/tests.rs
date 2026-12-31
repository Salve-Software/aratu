//! A program with a patch does as one that is built anew.

mod builds;

use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::Patch;
use crate::make::{Entrances, Impossible, Made, make, with_proofs};
use builds::{Linked, builds, command_for, show};

fn entrances() -> Entrances<'static> {
    static ROOTS: LazyLock<[&str; 1]> = LazyLock::new(|| [show()]);
    Entrances {
        roots: &*ROOTS,
        stay: &["_main", "main", "_start", "_start_c"],
        shared: &[],
        own: &["sample", "pier"],
        is_for_open_apps: false,
    }
}

fn patch_from(store: &Linked, now: &Linked) -> Result<Made, Impossible> {
    make(&store.build(), &now.build(), entrances())
}

fn shown_by(program: &Linked, patch: Option<&Patch>) -> String {
    let [shown, _] = told_by(program, patch);
    shown
}

fn told_by(program: &Linked, patch: Option<&Patch>) -> [String; 2] {
    let mut run = command_for(&program.file);
    if let Some(patch) = patch {
        run.arg(file_of(program, patch));
    }
    told_as_it_ran(run)
}

fn file_of(program: &Linked, patch: &Patch) -> PathBuf {
    static PATCHES: AtomicU32 = AtomicU32::new(0);
    let number = PATCHES.fetch_add(1, Ordering::Relaxed);
    let file = program.file.with_extension(format!("{number}.patch"));
    fs::write(&file, patch.to_bytes()).expect("a file for the patch");
    file
}

fn told_as_it_ran(mut run: Command) -> [String; 2] {
    let done = run.output().expect("the program");
    let [shown, told] =
        [done.stdout, done.stderr].map(|told| String::from_utf8(told).expect("texts"));
    assert!(done.status.success(), "{}: {told}", done.status);
    [shown, told]
}

#[test]
fn a_program_with_a_patch_does_as_the_new_one() {
    let [store, now, ..] = builds();
    let made = patch_from(store, now).expect("a patch");
    let expected = shown_by(now, None);
    assert_ne!(shown_by(store, None), expected);
    assert_eq!(shown_by(store, Some(&made.patch)), expected);
}

#[test]
fn a_program_that_runs_goes_on_as_the_new_one_from_its_start() {
    let [store, now, with_a_text, _] = builds();
    for next in [now, with_a_text, now] {
        let small = patch_from(store, next).expect("a patch");
        let open = Entrances {
            is_for_open_apps: true,
            ..entrances()
        };
        let made = make(&store.build(), &next.build(), open).expect("a patch");
        let patch = made.patch;
        assert!(small.patch.needs_a_start);
        assert_eq!(patch.needs_a_start, cfg!(not(target_vendor = "apple")));
        if patch.needs_a_start {
            continue;
        }
        assert!(small.functions.len() < made.functions.len());
        let mut run = command_for(&store.file);
        run.arg(file_of(store, &patch)).arg("while it runs");
        let [shown, _] = told_as_it_ran(run);
        let (before, after) = shown.split_once("and now\n").expect("both");
        assert_eq!(before, shown_by(store, None));
        assert_eq!(after, shown_by(next, None));
    }
}

#[test]
fn a_new_text_is_a_small_patch() {
    let [store, _, with_a_text, _] = builds();
    let made = patch_from(store, with_a_text).expect("a patch");
    let expected = shown_by(with_a_text, None);
    assert_ne!(shown_by(store, None), expected);
    assert_eq!(shown_by(store, Some(&made.patch)), expected);
    assert!(made.changed.len() <= 2, "{:?}", made.changed);
    assert!(made.functions.len() <= 8, "{:?}", made.functions);
    assert!(made.all > 200, "{} functions", made.all);
}

#[test]
fn what_did_not_change_needs_no_patch() {
    let [store, ..] = builds();
    let made = patch_from(store, store).expect("a patch");
    assert!(made.functions.is_empty() && made.patch.roots.is_empty());
}

#[test]
fn what_only_the_linker_collects_cannot_change() {
    let [store, .., with_a_pier] = builds();
    assert_ne!(shown_by(store, None), shown_by(with_a_pier, None));
    let told = patch_from(store, with_a_pier).expect_err("a third pier");
    assert!(told.0.contains("PIER"), "{told}");
}

#[test]
fn what_both_builds_know_by_its_name_stays_as_it_is() {
    let [store, now, with_a_text, _] = builds();
    let shared = Entrances {
        shared: &["_BUOY", "BUOY"],
        ..entrances()
    };
    let told = make(&store.build(), &now.build(), shared).expect_err("another buoy");
    assert!(told.0.contains("BUOY"), "{told}");
    make(&store.build(), &with_a_text.build(), shared).expect("the same buoy");
}

#[test]
fn the_calls_of_a_patch_are_those_of_the_new_build() {
    let [store, now, ..] = builds();
    let patch = patch_from(store, now).expect("a patch").patch;
    let [_, told] = told_by(store, Some(&patch));
    let mut calls = told.lines().map(|line| u64::from_str_radix(line, 16).ok());
    let mut next = || calls.find_map(|place| place.map(|place| now.function_at(place)));
    for expected in ["less", "show"] {
        let name = next().expect("one more call");
        assert!(
            name.contains(expected),
            "{name} instead of {expected}: {told}"
        );
    }
    assert_eq!(next(), None, "{told}");
    assert!(told.starts_with("the program\n") && told.ends_with("the program\n"));
}

// Some damage changes nothing: another number of the patch, or the way to one of two functions that are alike.
#[test]
fn a_damaged_patch_is_refused_or_does_as_the_new_build() {
    let [store, now, ..] = builds();
    let patch = patch_from(store, now).expect("a patch").patch;
    let expected = shown_by(now, None);
    let [refused, other] = [Cell::new(0), Cell::new(0)];
    let count = |cell: &Cell<u32>| cell.set(cell.get() + 1);
    with_proofs(&store.build(), &now.build(), entrances(), |prove| {
        prove(&patch).expect("it does as the new build");
        aratu_damage::read_damaged(&patch.to_bytes(), |copy| {
            let Ok(copy) = Patch::from_bytes(copy) else {
                return;
            };
            if prove(&copy).is_err() {
                count(&refused);
            } else if copy != patch {
                count(&other);
                assert_eq!(shown_by(store, Some(&copy)), expected);
            }
        });
    });
    let [refused, other] = [refused, other].map(Cell::into_inner);
    assert!(refused > 500 && other < 50, "{refused} and {other}");
}

#[test]
fn a_patch_is_written_and_read_the_same() {
    let [store, now, with_a_text, _] = builds();
    let patch = patch_from(store, now).expect("a patch").patch;
    assert_eq!(Patch::from_bytes(&patch.to_bytes()), Ok(patch));
    let small = patch_from(store, with_a_text).expect("a patch").patch;
    aratu_damage::read_damaged(&small.to_bytes(), |copy| drop(Patch::from_bytes(copy)));
}
