//! The system's back gesture and button.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_reactive::{Ignorable, Memo, context, memo, on_cleanup, untrack};
use aratu_shell::BackPreview;

use crate::IntoProp;
use crate::host::rest;
#[cfg(feature = "hosted")]
use crate::{apps::Kept, around};

pub(crate) struct Visibility(pub(crate) Box<dyn Fn() -> bool>);

pub(crate) struct WayBack(pub(crate) Box<dyn Fn() -> bool>);

struct BackHandler {
    id: u64,
    visibility: Option<Rc<Visibility>>,
    is_enabled: Box<dyn Fn() -> bool>,
    on_back: Box<dyn Fn()>,
    on_preview: Option<Box<dyn Fn(BackPreview)>>,
}

// The number of the last one, and all of them in the order of their numbers.
type Handlers = (u64, Vec<Rc<BackHandler>>);

thread_local! {
    static HANDLERS: RefCell<Handlers> = const { RefCell::new((0, Vec::new())) };
}

/// Calls `go` on back while this scope is mounted and visible and `open` is true. The last handler
/// registered has priority.
pub fn on_back<Kind, R: Ignorable>(open: impl IntoProp<bool, Kind>, go: impl Fn() -> R + 'static) {
    let go = move || {
        go();
    };
    add_handler(open.into_reader(), Box::new(go), None);
}

/// Returns whether what is being described is on a screen that a `stack` has over another one, for a
/// bar that has a button to go back then.
pub fn has_way_back() -> Memo<bool> {
    let way = context::<WayBack>();
    memo(move || way.as_ref().is_some_and(|way| (way.0)()))
}

pub(crate) fn on_back_previewed(
    open: impl Fn() -> bool + 'static,
    go: impl Fn() + 'static,
    preview: impl Fn(BackPreview) + 'static,
) {
    add_handler(Box::new(open), Box::new(go), Some(Box::new(preview)));
}

fn add_handler(
    open: Box<dyn Fn() -> bool>,
    go: Box<dyn Fn()>,
    preview: Option<Box<dyn Fn(BackPreview)>>,
) {
    let id = HANDLERS.with_borrow_mut(|(next, ways)| {
        *next += 1;
        ways.push(Rc::new(BackHandler {
            id: *next,
            visibility: context::<Visibility>(),
            is_enabled: open,
            on_back: go,
            on_preview: preview,
        }));
        *next
    });
    rest::note_change();
    on_cleanup(move || drop(take_handler(id)));
}

fn take_handler(id: u64) -> Option<Rc<BackHandler>> {
    HANDLERS.with_borrow_mut(|(_, ways)| {
        let at = ways.binary_search_by_key(&id, |way| way.id).ok()?;
        Some(ways.remove(at))
    })
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&HANDLERS, (0, Vec::new()));
}

pub(crate) fn reset() {
    let gone = HANDLERS.with_borrow_mut(|(_, ways)| std::mem::take(ways));
    drop(gone);
}

// Those of one screen follow each other, and the screen is asked once whether it is visible.
fn active_handler() -> Option<Rc<BackHandler>> {
    let mut asked: Option<(*const Visibility, bool)> = None;
    let mut is_seen = |screen: &Rc<Visibility>| {
        let known = asked.filter(|(other, _)| *other == Rc::as_ptr(screen));
        let is_seen = known.map_or_else(|| (screen.0)(), |(_, is_seen)| is_seen);
        asked = Some((Rc::as_ptr(screen), is_seen));
        is_seen
    };
    let mut is_open = |way: &Rc<BackHandler>| {
        way.visibility.as_ref().is_none_or(&mut is_seen) && (way.is_enabled)()
    };
    let count = HANDLERS.with_borrow(|(_, ways)| ways.len());
    let handler_at = |at| HANDLERS.with_borrow(|(_, ways)| ways.get(at).cloned());
    untrack(|| (0..count).rev().filter_map(handler_at).find(&mut is_open))
}

pub(crate) fn can_go_back() -> bool {
    active_handler().is_some()
}

/// Returns whether the next `go_back` goes to the screen below in a `stack`.
pub fn is_over_another_screen() -> bool {
    active_handler().is_some_and(|way| way.on_preview.is_some())
}

pub(crate) fn preview(step: BackPreview) {
    let way = active_handler();
    if let Some(preview) = way.as_ref().and_then(|way| way.on_preview.as_ref()) {
        preview(step);
    }
}

/// Goes back as the gesture and the button of the system do: by the last `on_back` that is open, or
/// to the screen below in a `stack`. Returns `false` if there is nowhere to go.
pub fn go_back() -> bool {
    if let Some(way) = active_handler() {
        (way.on_back)();
        return true;
    }
    #[cfg(feature = "hosted")]
    if around::can_leave() {
        around::leave();
        return true;
    }
    false
}
