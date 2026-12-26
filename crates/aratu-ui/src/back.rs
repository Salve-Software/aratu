//! The system's back gesture and button.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_reactive::{Ignorable, Memo, context, memo, on_cleanup, untrack};
use aratu_shell::BackPreview;

use crate::IntoProp;
use crate::host::rest;

pub(crate) struct Visibility(pub(crate) Box<dyn Fn() -> bool>);

pub(crate) struct WayBack(pub(crate) Box<dyn Fn() -> bool>);

#[derive(Clone)]
struct BackHandler {
    id: u64,
    visibility: Option<Rc<Visibility>>,
    is_enabled: Rc<dyn Fn() -> bool>,
    on_back: Rc<dyn Fn()>,
    on_preview: Option<Rc<dyn Fn(BackPreview)>>,
}

thread_local! {
    static HANDLERS: RefCell<(u64, Vec<BackHandler>)> = const { RefCell::new((0, Vec::new())) };
}

/// Calls `go` on back while this scope is mounted and visible and `open` is true. The last handler
/// registered has priority.
pub fn on_back<Kind, R: Ignorable>(open: impl IntoProp<bool, Kind>, go: impl Fn() -> R + 'static) {
    let go = move || {
        go();
    };
    add_handler(open.into_reader().into(), Rc::new(go), None);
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
    add_handler(Rc::new(open), Rc::new(go), Some(Rc::new(preview)));
}

fn add_handler(
    open: Rc<dyn Fn() -> bool>,
    go: Rc<dyn Fn()>,
    preview: Option<Rc<dyn Fn(BackPreview)>>,
) {
    let id = HANDLERS.with_borrow_mut(|(next, ways)| {
        *next += 1;
        ways.push(BackHandler {
            id: *next,
            visibility: context::<Visibility>(),
            is_enabled: open,
            on_back: go,
            on_preview: preview,
        });
        *next
    });
    rest::note_change();
    on_cleanup(move || HANDLERS.with_borrow_mut(|(_, ways)| ways.retain(|way| way.id != id)));
}

pub(crate) fn reset() {
    let gone = HANDLERS.with_borrow_mut(|(_, ways)| std::mem::take(ways));
    drop(gone);
}

fn active_handler() -> Option<BackHandler> {
    let ways = HANDLERS.with_borrow(|(_, ways)| ways.clone());
    let open = |way: &BackHandler| {
        way.visibility.as_ref().is_none_or(|seen| (seen.0)()) && (way.is_enabled)()
    };
    untrack(|| ways.into_iter().rev().find(open))
}

pub(crate) fn can_go_back() -> bool {
    active_handler().is_some()
}

pub(crate) fn preview(step: BackPreview) {
    if let Some(preview) = active_handler().and_then(|way| way.on_preview) {
        preview(step);
    }
}

/// Goes back as the gesture and the button of the system do: by the last `on_back` that is open, or
/// to the screen below in a `stack`. Returns `false` if there is nowhere to go.
pub fn go_back() -> bool {
    let way = active_handler();
    if let Some(way) = &way {
        (way.on_back)();
    }
    way.is_some()
}
