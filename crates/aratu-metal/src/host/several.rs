//! Several apps on the main thread, each in a view of another app. One of them is the current one. What
//! the others have in thread locals is kept aside until something comes for them.

use std::cell::{Cell, RefCell};
use std::mem;
use std::thread::LocalKey;
use std::time::Duration;

use dispatch2::{DispatchQueue, DispatchTime};

use super::{is_busy, take_host, with_host};

const WAIT_FOR_ANOTHER: Duration = Duration::from_millis(5);

/// The app that something of the system belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AppId(u32);

#[derive(Default)]
pub(crate) struct Kept(Vec<Box<dyn FnMut()>>);

struct OpenApp {
    id: AppId,
    kept: Kept,
}

// One in the middle of the turn of another app ends with that one as it was.
pub(crate) struct Turn {
    interrupted: Option<AppId>,
    is_inside_another: bool,
}

thread_local! {
    static CURRENT: Cell<AppId> = const { Cell::new(AppId::NOBODY) };
    static LAST: Cell<u32> = const { Cell::new(0) };
    static IS_IN_TURN: Cell<bool> = const { Cell::new(false) };
    static OPEN: RefCell<Vec<OpenApp>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn each_app(act: impl Fn() + Clone + Send + 'static) {
    let apps = OPEN.with_borrow(|open| open.iter().map(|app| app.id).collect::<Vec<_>>());
    for app in apps {
        app.run_soon(act.clone());
    }
}

impl AppId {
    const NOBODY: Self = Self(0);

    /// Returns the app that has the turn, or the last one that had it.
    pub fn current() -> Self {
        CURRENT.get()
    }

    pub(crate) fn open(mut kept: Kept) -> Self {
        super::keep_per_app(&mut kept);
        let id = Self(LAST.get() + 1);
        LAST.set(id.0);
        OPEN.with_borrow_mut(|open| open.push(OpenApp { id, kept }));
        id
    }

    fn is_open(self) -> bool {
        OPEN.with_borrow(|open| open.iter().any(|app| app.id == self))
    }

    // `None` if the app is closed, or if another one is at work, in the middle of which it cannot come.
    pub(crate) fn begin_turn(self) -> Option<Turn> {
        let before = CURRENT.get();
        if before != self && (is_busy() || !self.is_open()) {
            return None;
        }
        let is_inside_another = IS_IN_TURN.replace(true);
        if before != self {
            switch_to(self);
        }
        Some(Turn {
            interrupted: Some(before).filter(|_| is_inside_another && before != self),
            is_inside_another,
        })
    }

    pub(crate) fn run_soon(self, act: impl FnOnce() + Send + 'static) {
        if let Some(_turn) = self.begin_turn() {
            act();
        } else if self.is_open() {
            let when = DispatchTime::try_from(WAIT_FOR_ANOTHER).unwrap_or(DispatchTime::NOW);
            let _ = DispatchQueue::main().after(when, move || self.run_soon(act));
        }
    }

    pub(crate) fn close(self) {
        self.run_soon(move || {
            with_host(|host| host.closed());
            with_host(|host| host.set_current(false));
            drop(take_host());
            CURRENT.set(Self::NOBODY);
            let closed = OPEN.with_borrow_mut(|open| {
                let at = open.iter().position(|app| app.id == self)?;
                Some(open.remove(at))
            });
            if let Some(mut closed) = closed {
                closed.kept.swap();
            }
        });
    }
}

fn switch_to(app: AppId) {
    let next = if app.is_open() { app } else { AppId::NOBODY };
    with_host(|host| host.set_current(false));
    swap_kept_of(CURRENT.replace(next));
    swap_kept_of(next);
    with_host(|host| host.set_current(true));
}

fn swap_kept_of(app: AppId) {
    let replace_kept = |new: Kept| {
        OPEN.with_borrow_mut(|open| {
            let app = open.iter_mut().find(|open| open.id == app);
            app.map(|app| mem::replace(&mut app.kept, new))
        })
    };
    if let Some(mut kept) = replace_kept(Kept::default()) {
        kept.swap();
        replace_kept(kept);
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(interrupted) = self.interrupted {
            switch_to(interrupted);
        }
        IS_IN_TURN.set(self.is_inside_another);
    }
}

impl Kept {
    pub(crate) fn cell<T: 'static>(&mut self, place: &'static LocalKey<Cell<T>>, own: T) {
        let own = Cell::new(own);
        let swap = move || place.with(|place| place.swap(&own));
        self.0.push(Box::new(swap));
    }

    pub(crate) fn ref_cell<T: 'static>(
        &mut self,
        place: &'static LocalKey<RefCell<T>>,
        mut own: T,
    ) {
        let swap = move || place.with_borrow_mut(|place| mem::swap(place, &mut own));
        self.0.push(Box::new(swap));
    }

    fn swap(&mut self) {
        for swap in &mut self.0 {
            swap();
        }
    }
}
