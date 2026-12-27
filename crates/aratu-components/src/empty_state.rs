//! What a page shows in place of its content: nothing there yet, failed, loading.

use aratu_ui::{
    Align, Element, Icon, Ignorable, Insets, IntoText, Length, Side, Spring, TextAlign, Transition,
    column, icon, safe_area, scroll,
};

use crate::button::{Button, ButtonKind, button};
use crate::progress::spinner;
use crate::text::{caption, heading};
use crate::theme;

const WARNING: Icon = Icon::new(include_str!("../icons/warning.svg"));
const ICON_SIZE: f32 = 52.0;
const SPINNER_SIZE: f32 = 36.0;
const WIDEST: f32 = 340.0;
const MOTION: Spring = Spring::new(4.0, 1.0);
// What cannot be seen at all is not read, and a test looks for it right after a tap.
const HARDLY_SEEN: f32 = 0.01;

/// A state of a page that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct EmptyState {
    picture: Option<Element>,
    title: Option<Element>,
    message: Option<Element>,
    actions: Vec<Button>,
    is_loading: bool,
}

/// What a page shows where there is nothing yet: a title in the middle of the room that is left, with
/// what the methods add. `one_of` goes from it to a list, or to the other states here.
#[track_caller]
pub fn empty_state<Kind>(title: impl IntoText<Kind>) -> EmptyState {
    EmptyState {
        title: Some(centered(heading(title))),
        ..EmptyState::nothing()
    }
}

/// Like `empty_state`, for what could not be loaded, with the icon of a warning.
#[track_caller]
pub fn error_state<Kind>(title: impl IntoText<Kind>) -> EmptyState {
    empty_state(title).icon(WARNING)
}

/// Like `empty_state`, for what is on its way: a spinner, and a `message` if it needs one.
#[track_caller]
pub fn loading_state() -> EmptyState {
    EmptyState {
        picture: Some(spinner().font_size(SPINNER_SIZE)),
        is_loading: true,
        ..EmptyState::nothing()
    }
}

fn centered(text: Element) -> Element {
    text.text_align(TextAlign::Center).optimal_line_breaks()
}

impl EmptyState {
    fn nothing() -> Self {
        Self {
            picture: None,
            title: None,
            message: None,
            actions: Vec::new(),
            is_loading: false,
        }
    }

    /// Shows an icon over the title.
    pub fn icon(self, image: Icon) -> Self {
        self.picture(icon(image).font_size(ICON_SIZE).color(theme::muted_text))
    }

    /// Shows an element over the title, such as an image with a size.
    pub fn picture(mut self, picture: impl Into<Element>) -> Self {
        self.picture = Some(picture.into());
        self
    }

    /// Says a little more under the title.
    pub fn message<Kind>(mut self, message: impl IntoText<Kind>) -> Self {
        self.message = Some(centered(caption(message).font_size(15.0)));
        self
    }

    /// Adds a button. The first one is the one that is expected to be tapped.
    #[track_caller]
    pub fn action<Kind, R: Ignorable>(
        mut self,
        label: impl IntoText<Kind>,
        on_tap: impl FnMut() -> R + 'static,
    ) -> Self {
        let kind = if self.actions.is_empty() {
            ButtonKind::Primary
        } else {
            ButtonKind::Plain
        };
        self.actions.push(button(label).kind(kind).on_tap(on_tap));
        self
    }
}

impl From<EmptyState> for Element {
    #[track_caller]
    fn from(state: EmptyState) -> Self {
        let is_said = state.is_loading && state.message.is_some();
        let picture = state.picture.map(|picture| {
            if is_said {
                picture.accessibility_hidden()
            } else {
                picture
            }
        });
        let texts = column()
            .max_width(WIDEST)
            .gap(6.0)
            .children(state.title)
            .children(state.message);
        let actions = column()
            .align(Align::Center)
            .gap(4.0)
            .margin_edges(Insets::top(8.0))
            .children(state.actions);
        let content = column()
            .length(Side::MinHeight, Length::Fraction(1.0))
            .center()
            .gap(12.0)
            .padding_edges(|| Insets::all(24.0) + Insets::bottom(safe_area().bottom))
            .children(picture)
            .child(texts)
            .child(actions);
        let fade = Transition::fade().opacity(HARDLY_SEEN).spring(MOTION);
        scroll().grow(1.0).child(content).transition(fade)
    }
}
