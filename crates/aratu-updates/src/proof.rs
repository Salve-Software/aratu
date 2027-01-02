//! Whether an app runs well with its update. Each start has to show it anew: two that never did are enough to go back.
//! One that nobody sees, as to draw a widget or to end a transfer, says nothing of it.

#[cfg(target_os = "ios")]
use std::env;
use std::panic;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
#[cfg(all(target_os = "android", feature = "entry"))]
use std::thread;
use std::time::Duration;

use aratu_ui::{
    AppState, after, app_state, background, effect, is_unseen, spawn, unowned, works_unseen,
};

use crate::began::{RUNS_AN_UPDATE, number_in};
use crate::disk::Disk;
use crate::state::State;

const LONG_ENOUGH: Duration = Duration::from_secs(5);
const UNTIL_SOMEBODY_SEES_IT: Duration = Duration::from_secs(2);

const COUNTS: u64 = 1 << 62;
const WENT_WELL: u64 = 1 << 61;
const HAS_AN_APP: u64 = 1 << 60;

#[derive(Clone)]
pub(crate) struct Proof {
    disk: Disk,
    number: u32,
    start: &'static AtomicU64,
}

impl Proof {
    // Before the update does anything, as it may be what ends the app.
    pub(crate) fn begin(disk: &Disk, start: &'static AtomicU64) -> Option<Self> {
        disk.state()?.installed?;
        let counts = !is_only_got_ready();
        let number = disk.change(|state| state.begin(counts)).ok()??;
        let counts = if counts { COUNTS } else { 0 };
        start.fetch_or(
            RUNS_AN_UPDATE | counts | u64::from(number),
            Ordering::Relaxed,
        );
        Self::of_this_start(disk, start)
    }

    pub(crate) fn begin_again(disk: &Disk, start: &'static AtomicU64) -> Option<Self> {
        let number = disk.change(|state| state.begin(true)).ok()??;
        let how = RUNS_AN_UPDATE | COUNTS | u64::from(number);
        start.store(how, Ordering::Relaxed);
        Self::of_this_start(disk, start)
    }

    pub(crate) fn of_this_start(disk: &Disk, start: &'static AtomicU64) -> Option<Self> {
        Some(Self {
            disk: disk.clone(),
            number: number_in(start.load(Ordering::Relaxed))?,
            start,
        })
    }

    pub(crate) fn number(&self) -> u32 {
        self.number
    }

    pub(crate) fn follow(&'static self) {
        self.start.fetch_or(HAS_AN_APP, Ordering::Relaxed);
        if is_unseen() {
            self.says_nothing();
            return;
        }
        go_back_after_a_panic(self.disk.clone(), self.start);
        if !is_only_got_ready() {
            self.counts();
        }
        unowned(|| self.follow_the_app());
    }

    fn follow_the_app(&'static self) {
        spawn(async {
            if works_unseen() {
                self.says_nothing();
            }
        });
        let nobody_came = after(UNTIL_SOMEBODY_SEES_IT, || self.says_nothing());
        effect(move || match app_state() {
            AppState::Hidden => self.says_nothing(),
            AppState::Inactive if !cfg!(target_os = "macos") => {}
            AppState::Active | AppState::Inactive => {
                nobody_came.cancel();
                self.counts();
                after(LONG_ENOUGH, || {
                    spawn(background(|| self.went_well()));
                });
            }
        });
    }

    fn counts(&self) {
        self.change(COUNTS, |disk| disk.change(|state| state.count(self.number)));
    }

    fn says_nothing(&self) {
        self.change(0, |disk| disk.change(|state| state.take_back(self.number)));
    }

    fn went_well(&self) {
        self.change(WENT_WELL, |disk| {
            disk.change(|state| state.went_well(self.number))
        });
    }

    fn change(&self, to: u64, keep: impl FnOnce(&Disk) -> std::io::Result<()>) {
        static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let how = self.start.load(Ordering::Relaxed);
        let runs_no_more = number_in(how) != Some(self.number);
        if runs_no_more || how & (COUNTS | WENT_WELL) == to || how & WENT_WELL != 0 {
            return;
        }
        self.start.fetch_and(!COUNTS, Ordering::Relaxed);
        self.start.fetch_or(to, Ordering::Relaxed);
        if let Err(error) = keep(&self.disk) {
            eprintln!("aratu: how the update runs is not kept: {error}");
        }
    }

    fn broke(&self) {
        let _is_kept = self.disk.change(|state| state.give_up(self.number));
    }

    pub(crate) fn is_refused(&self) {
        self.does_not_run(|state| state.give_up(self.number));
    }

    pub(crate) fn is_not_here(&self) {
        self.does_not_run(|state| state.forget(self.number));
    }

    fn does_not_run(&self, keep: impl FnOnce(&mut State)) {
        self.start
            .fetch_and(!(RUNS_AN_UPDATE | COUNTS), Ordering::Relaxed);
        let _is_kept = self.disk.change(keep);
    }

    #[cfg(all(target_os = "android", feature = "entry"))]
    pub(crate) fn follow_a_process_without_an_app(&self) {
        let this = self.clone();
        let wait = move || {
            thread::sleep(UNTIL_SOMEBODY_SEES_IT);
            if this.start.load(Ordering::Relaxed) & HAS_AN_APP == 0 {
                this.says_nothing();
            }
        };
        let _ = thread::Builder::new()
            .name("aratu-updates".into())
            .spawn(wait);
    }
}

fn go_back_after_a_panic(disk: Disk, start: &'static AtomicU64) {
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |told| {
        let proof = Proof::of_this_start(&disk, start);
        if let Some(proof) = proof.filter(|_| start.load(Ordering::Relaxed) & WENT_WELL == 0) {
            proof.broke();
        }
        before(told);
    }));
}

// An iPhone begins an app ahead of time, up to where its interface would start, and may end it without showing it.
#[cfg(target_os = "ios")]
fn is_only_got_ready() -> bool {
    env::var_os("ActivePrewarm").is_some_and(|told| told == "1")
}

#[cfg(not(target_os = "ios"))]
fn is_only_got_ready() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, column};

    use super::*;

    fn begin(disk: &Disk) -> Option<Proof> {
        Proof::begin(disk, Box::leak(Box::default()))
    }

    fn open(disk: &Disk) -> (&'static Proof, Headless) {
        let proof: &'static Proof = Box::leak(Box::new(begin(disk).expect("an update")));
        let app = Headless::new(100.0, 100.0, 1.0, || {
            proof.follow_the_app();
            column()
        });
        (proof, app)
    }

    fn disk_with_an_update(name: &str) -> Disk {
        let folder = format!("aratu-proof-{name}-{}", std::process::id());
        let disk = Disk::at(std::env::temp_dir().join(folder));
        let installed = disk.change(|state| state.install(Some(3)));
        installed.expect("room");
        disk
    }

    fn starts_until_it_goes_back(disk: &Disk) -> usize {
        let starts = std::iter::from_fn(|| begin(disk)).count();
        assert_eq!(disk.state().expect("a state").broke, [3]);
        disk.remove();
        starts
    }

    #[test]
    fn an_app_that_somebody_uses_for_5_seconds_runs_well() {
        let disk = disk_with_an_update("used");
        begin(&disk).expect("an update, which breaks");
        let (proof, mut app) = open(&disk);
        app.set_app_state(AppState::Active);
        app.advance(4.0);
        assert_eq!(disk.state().expect("a state").begin(true), None);
        app.advance(2.0);
        while proof.start.load(Ordering::Relaxed) & WENT_WELL == 0 {
            std::thread::yield_now();
        }
        app.set_app_state(AppState::Hidden);
        assert_eq!(starts_until_it_goes_back(&disk), 2, "those before are gone");
    }

    #[test]
    fn one_that_is_left_at_once_says_nothing() {
        let disk = disk_with_an_update("left");
        begin(&disk).expect("an update, which breaks");
        let (_, mut app) = open(&disk);
        app.set_app_state(AppState::Active);
        app.advance(1.0);
        app.set_app_state(AppState::Hidden);
        assert_eq!(starts_until_it_goes_back(&disk), 1);
    }

    #[test]
    fn one_that_breaks_as_somebody_comes_back_counts_again() {
        let disk = disk_with_an_update("back");
        let (_, mut app) = open(&disk);
        app.set_app_state(AppState::Hidden);
        app.set_app_state(AppState::Active);
        app.advance(1.0);
        assert_eq!(starts_until_it_goes_back(&disk), 1);
    }

    #[test]
    fn one_that_cannot_be_read_does_not_run() {
        let disk = disk_with_an_update("unread");
        let proof = begin(&disk).expect("an update");
        assert!(Proof::of_this_start(&disk, proof.start).is_some());
        proof.is_not_here();
        assert!(Proof::of_this_start(&disk, proof.start).is_none());
        let state = disk.state().expect("a state");
        assert_eq!((state.installed, &*state.broke), (None, &[][..]));
        disk.remove();
    }

    #[test]
    fn a_panic_is_enough_to_go_back() {
        let disk = disk_with_an_update("panic");
        begin(&disk).expect("an update").broke();
        assert_eq!(starts_until_it_goes_back(&disk), 0);
    }
}
