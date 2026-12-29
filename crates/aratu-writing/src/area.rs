//! The elements that show a text, and in which it is written.

use std::rc::Rc;

use aratu_ui::{Element, kept_area};

use crate::Editor;

/// A field of several lines for a text with styles. It takes the style properties of `text`, and those of
/// a `text_area`, such as `placeholder`, `focused` and `max_lines`.
#[track_caller]
pub fn rich_area(editor: Editor) -> Element {
    kept_area(editor.compose(), Rc::new(editor), editor.selected())
}
