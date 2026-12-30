//! The parts of a widget that open the app at a place of their own.

use std::cell::RefCell;

use aratu_ui::{Element, ElementRef, element_ref};

thread_local! {
    static LINKS: RefCell<Vec<(String, ElementRef)>> = const { RefCell::new(Vec::new()) };
}

/// Opens the app by one of its links when this part of a widget is tapped. Android has that since version 12, and opens
/// the link of the whole widget before.
#[track_caller]
pub fn link(link: impl Into<String>, element: impl Into<Element>) -> Element {
    let (link, part) = (link.into(), element_ref());
    LINKS.with_borrow_mut(|links| links.push((link, part)));
    element.into().reference(part)
}

pub(crate) fn forget() {
    LINKS.take();
}

// Each with its left, its top, its width and its height.
pub(crate) fn take() -> Vec<(String, [f32; 4])> {
    let links = LINKS.take().into_iter();
    let placed = links.filter_map(|(link, part)| {
        let frame = part.frame()?;
        Some((link, [frame.x, frame.y, frame.w, frame.h]))
    });
    placed.collect()
}
