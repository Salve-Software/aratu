//! A whole screen: a bar, what scrolls under it, and what stays at the bottom.

use std::hash::Hash;

use aratu_ui::{
    Element, Icon, Ignorable, Insets, IntoItems, IntoProp, IntoText, KeyboardDismiss, Signal,
    column, safe_area, scroll,
};

use crate::navigation::{NavBar, nav_bar};

const PADDING: f32 = 16.0;
const FOOTER_PADDING: f32 = 12.0;
const ROOM_OVER_WHAT_COVERS: f32 = 8.0;

/// A page that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Page {
    bar: NavBar,
    content: Element,
    is_filled: bool,
    footer: Option<Element>,
}

/// A whole screen, as for a `stack`: a `nav_bar` with a title, and its children one below the other in
/// what scrolls. It keeps clear of the edges of the phone and of the keyboard.
#[track_caller]
pub fn page<Kind>(title: impl IntoText<Kind>) -> Page {
    let content = scroll()
        .padding(PADDING)
        .gap(PADDING)
        .keyboard_dismiss(KeyboardDismiss::Interactive);
    Page {
        bar: nav_bar(title),
        content,
        is_filled: false,
        footer: None,
    }
}

impl Page {
    /// Has the button to go back do this. Without it, it goes to the screen that is under this one.
    pub fn on_back<R: Ignorable>(mut self, handler: impl FnMut() -> R + 'static) -> Self {
        self.bar = self.bar.on_back(handler);
        self
    }

    /// Leaves out the button to go back.
    pub fn without_back(mut self) -> Self {
        self.bar = self.bar.without_back();
        self
    }

    /// Adds an icon to tap at the end of the bar, as an `icon_button`.
    pub fn action<IconKind, LabelKind, R: Ignorable>(
        mut self,
        icon: impl IntoProp<Icon, IconKind>,
        label: impl IntoText<LabelKind>,
        on_tap: impl FnMut() -> R + 'static,
    ) -> Self {
        self.bar = self.bar.action(icon, label, on_tap);
        self
    }

    /// Adds an element at the end of the bar, such as a small `button`.
    pub fn trailing(mut self, element: impl Into<Element>) -> Self {
        self.bar = self.bar.trailing(element);
        self
    }

    /// Sets the room between the children, 16 points by default.
    pub fn gap(mut self, points: f32) -> Self {
        self.content = self.content.gap(points);
        self
    }

    #[track_caller]
    pub fn child(mut self, child: impl Into<Element>) -> Self {
        self.content = self.content.child(child);
        self
    }

    #[track_caller]
    pub fn children<E: Into<Element>>(mut self, children: impl IntoIterator<Item = E>) -> Self {
        self.content = self.content.children(children);
        self
    }

    /// Adds one child for each item, as `Element::each` does.
    pub fn each<T: PartialEq + 'static, K: Hash, Kind>(
        mut self,
        items: impl IntoItems<T, Kind>,
        key: impl Fn(&T) -> K + 'static,
        child: impl Fn(Signal<T>) -> Element + 'static,
    ) -> Self {
        self.content = self.content.each(items, key, child);
        self
    }

    /// Fills the page from edge to edge, in place of children: with a list, which goes on under what
    /// covers its end, or with one of several states, of which some scroll by themselves.
    pub fn filled_by(mut self, content: impl Into<Element>) -> Self {
        self.content = content.into();
        self.is_filled = true;
        self
    }

    /// Keeps an element at the bottom, under what scrolls and over the keyboard, as a button to save.
    /// It has as much room around it as the children.
    pub fn footer(mut self, footer: impl Into<Element>) -> Self {
        self.footer = Some(footer.into());
        self
    }
}

impl From<Page> for Element {
    #[track_caller]
    fn from(page: Page) -> Self {
        let has_footer = page.footer.is_some();
        let covered = move || {
            let below = if has_footer { 0.0 } else { safe_area().bottom };
            Insets::bottom(below)
        };
        let area = column().flex(1.0).padding_edges(|| Insets {
            top: 0.0,
            bottom: 0.0,
            ..safe_area()
        });
        let area = if page.is_filled {
            let content = page.content.flex(1.0);
            area.child(content).content_insets_within(covered)
        } else {
            let content = page.content.flex(1.0);
            area.child(content.padding_bottom(move || PADDING + covered().bottom))
        };
        let footer = page.footer.map(|footer| {
            let below = || (safe_area().bottom + ROOM_OVER_WHAT_COVERS).max(PADDING);
            column()
                .shrink(0.0)
                .padding_edges(move || Insets {
                    top: FOOTER_PADDING,
                    left: safe_area().left + PADDING,
                    right: safe_area().right + PADDING,
                    bottom: below(),
                })
                .child(footer)
        });
        column().child(page.bar).child(area).children(footer)
    }
}
