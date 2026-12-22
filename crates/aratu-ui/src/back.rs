//! Going back: what the system's back gesture or button does before it leaves the app.

#![cfg_attr(
    target_os = "android",
    allow(
        clippy::missing_const_for_thread_local,
        reason = "the macro expands to it where thread locals are not native"
    )
)]

use std::cell::RefCell;
use std::rc::Rc;

use aratu_reactive::{context, on_cleanup, untrack};
use aratu_shell::BackPreview;

/// Whether what is mounted inside is in sight; provided by what covers its content with more.
pub(crate) struct InSight(pub(crate) Box<dyn Fn() -> bool>);

#[derive(Clone)]
struct Way {
    id: u64,
    sight: Option<Rc<InSight>>,
    open: Rc<dyn Fn() -> bool>,
    go: Rc<dyn Fn()>,
    preview: Option<Rc<dyn Fn(BackPreview)>>,
}

thread_local! {
    static WAYS: RefCell<(u64, Vec<Way>)> = const { RefCell::new((0, Vec::new())) };
}

/// While it is mounted, in sight and `open`, going back calls `go`; the last one mounted wins.
pub fn on_back(open: impl Fn() -> bool + 'static, go: impl Fn() + 'static) {
    add_way(Rc::new(open), Rc::new(go), None);
}

/// As `on_back`, and `preview` follows the system's gesture on its way, before `go` or not.
pub(crate) fn on_back_previewed(
    open: impl Fn() -> bool + 'static,
    go: impl Fn() + 'static,
    preview: impl Fn(BackPreview) + 'static,
) {
    add_way(Rc::new(open), Rc::new(go), Some(Rc::new(preview)));
}

fn add_way(open: Rc<dyn Fn() -> bool>, go: Rc<dyn Fn()>, preview: Option<Rc<dyn Fn(BackPreview)>>) {
    let id = WAYS.with_borrow_mut(|(next, ways)| {
        *next += 1;
        ways.push(Way {
            id: *next,
            sight: context::<InSight>(),
            open,
            go,
            preview,
        });
        *next
    });
    on_cleanup(move || WAYS.with_borrow_mut(|(_, ways)| ways.retain(|way| way.id != id)));
}

/// The way back there is now.
fn way() -> Option<Way> {
    let ways = WAYS.with_borrow(|(_, ways)| ways.clone());
    let open = |way: &Way| way.sight.as_ref().is_none_or(|seen| (seen.0)()) && (way.open)();
    untrack(|| ways.into_iter().rev().find(open))
}

pub(crate) fn leads_somewhere() -> bool {
    way().is_some()
}

/// Shows where the way back leads while the gesture is on its way, if it shows anything.
pub(crate) fn preview(step: BackPreview) {
    if let Some(preview) = way().and_then(|way| way.preview) {
        preview(step);
    }
}

/// Goes back inside the app; `false` when there is nowhere to go.
pub(crate) fn go_back() -> bool {
    let way = way();
    if let Some(way) = &way {
        (way.go)();
    }
    way.is_some()
}
