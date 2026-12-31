//! This platform has no views to show.

use aratu::NativeView;

pub(crate) fn slider() -> NativeView {
    NativeView::default()
}

pub(crate) fn label(_text: &'static str) -> NativeView {
    NativeView::default()
}

pub(crate) fn field(_hint: &'static str) -> NativeView {
    NativeView::default()
}

pub(crate) fn menu(_options: &'static [&'static str]) -> NativeView {
    NativeView::default()
}
