//! The system's back gesture and button.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_reactive::{context, on_cleanup, untrack};
use aratu_shell::BackPreview;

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

/// Calls `go` on back while this scope is mounted and visible and `open` is true. The last handler
/// registered has priority.
pub fn on_back(open: impl Fn() -> bool + 'static, go: impl Fn() + 'static) {
    add_way(Rc::new(open), Rc::new(go), None);
}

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

fn way() -> Option<Way> {
    let ways = WAYS.with_borrow(|(_, ways)| ways.clone());
    let open = |way: &Way| way.sight.as_ref().is_none_or(|seen| (seen.0)()) && (way.open)();
    untrack(|| ways.into_iter().rev().find(open))
}

pub(crate) fn leads_somewhere() -> bool {
    way().is_some()
}

pub(crate) fn preview(step: BackPreview) {
    if let Some(preview) = way().and_then(|way| way.preview) {
        preview(step);
    }
}

pub(crate) fn go_back() -> bool {
    let way = way();
    if let Some(way) = &way {
        (way.go)();
    }
    way.is_some()
}
