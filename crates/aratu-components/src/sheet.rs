//! A sheet that comes up from the bottom of the window.

mod rise;
#[cfg(test)]
mod tests;

use std::rc::Rc;

use aratu_ui::{
    Corners, Element, Insets, Justify, PanAxis, Rgba, Shadow, Signal, column, memo, on_back,
    overlay, provide_safe_area, row, window_safe_area,
};

use crate::theme;
use rise::{Rise, whole_height};

const MAX_WIDTH: f32 = 560.0;
pub(crate) const SCRIM: Rgba = Rgba::rgb(0, 0, 0);
pub(crate) const SCRIM_OPACITY: f32 = 0.45;

/// A sheet that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Sheet {
    is_open: Signal<bool>,
    content: Rc<dyn Fn() -> Element>,
    is_dismissible: bool,
    is_padded: bool,
    stops: Rc<[f32]>,
    stop: Option<Signal<usize>>,
}

/// Content in a sheet over the app, while `is_open` is true. A drag, a tap outside and going back
/// close it. It can be anywhere in the tree, where it takes no space.
pub fn sheet(is_open: Signal<bool>, content: impl Fn() -> Element + 'static) -> Sheet {
    Sheet {
        is_open,
        content: Rc::new(content),
        is_dismissible: true,
        is_padded: true,
        stops: Rc::new([]),
        stop: None,
    }
}

impl Sheet {
    /// Leaves closing the sheet to its content.
    pub fn not_dismissible(mut self) -> Self {
        self.is_dismissible = false;
        self
    }

    /// Leaves the edges of the sheet to its content, for a list that goes on under them. What covers
    /// them is in `safe_area`.
    pub fn edge_to_edge(mut self) -> Self {
        self.is_padded = false;
        self
    }

    /// Sets the heights where the sheet rests, as parts of the window, from the lowest up. A drag
    /// takes it from one to another, also on a list inside. Without them it is as tall as its content.
    pub fn stops(mut self, parts: impl Into<Rc<[f32]>>) -> Self {
        self.stops = parts.into();
        assert!(
            self.stops.is_sorted() && self.stops.iter().all(|part| (0.0..=1.0).contains(part)),
            "the stops of a sheet go up, from 0 to 1"
        );
        self
    }

    /// Ties the stop where the sheet rests, counted from 0, to a signal.
    pub fn at_stop(mut self, stop: Signal<usize>) -> Self {
        self.stop = Some(stop);
        self
    }
}

impl From<Sheet> for Element {
    #[track_caller]
    fn from(sheet: Sheet) -> Self {
        let Sheet {
            is_open,
            content,
            is_dismissible,
            is_padded,
            stops,
            stop,
        } = sheet;
        let rise = Rc::new(Rise::new(is_open, is_dismissible, stops, stop));
        rise.follow_signals();
        let hidden = rise.hidden;
        let is_mounted = memo(move || is_open.get() || hidden.get() < 1.0);
        overlay(is_mounted, move || open_sheet(&rise, is_padded, &*content))
    }
}

fn covered() -> Insets {
    Insets::bottom(window_safe_area().bottom)
}

fn open_sheet(rise: &Rc<Rise>, is_padded: bool, content: &dyn Fn() -> Element) -> Element {
    let (is_open, is_dismissible, hidden) = (rise.is_open, rise.is_dismissible, rise.hidden);
    let dismiss = move || {
        if is_dismissible {
            is_open.set(false);
        }
    };
    on_back(move || is_open.get(), dismiss);
    provide_safe_area(move || {
        if is_padded {
            Insets::default()
        } else {
            covered()
        }
    });
    let scrim = row()
        .absolute()
        .inset(0.0)
        .background(SCRIM)
        .opacity(move || (1.0 - hidden.get()).clamp(0.0, 1.0) * SCRIM_OPACITY)
        .on_tap(dismiss)
        .accessibility_hidden();
    let has_stops = !rise.stops.is_empty();
    let handle = row().size(36.0, 5.0).radius(2.5).background(theme::border);
    let grip = row()
        .height(22.0)
        .shrink(0.0)
        .center()
        .children((is_dismissible || has_stops).then_some(handle));
    let mut content = content();
    if has_stops {
        content = content.flex(1.0);
    }
    let (dragged, inside) = (Rc::clone(rise), Rc::clone(rise));
    let mut panel = column()
        .flex(1.0)
        .max_width(MAX_WIDTH)
        .max_height(whole_height)
        .radius(24.0)
        .corners(Corners::TOP)
        .background(theme::surface)
        .shadow(Shadow {
            color: Rgba::new(0, 0, 0, 50),
            blur: 28.0,
            offset: [0.0, -2.0],
            spread: 0.0,
        })
        .padding_edges(move || {
            if is_padded {
                Insets::horizontal(20.0) + Insets::bottom(20.0) + covered()
            } else {
                Insets::default()
            }
        })
        .measure(rise.panel)
        .slide(move || [0.0, hidden.get()])
        .on_pan(PanAxis::Vertical, move |pan| dragged.pan(pan))
        .on_inner_drag(move |drag| inside.take_inner_drag(drag))
        .child(grip)
        .child(content);
    if has_stops {
        let rise = Rc::clone(rise);
        panel = panel.height(move || rise.height());
    }
    let place = row()
        .absolute()
        .left(0.0)
        .right(0.0)
        .bottom(0.0)
        .justify(Justify::Center)
        .child(panel);
    column()
        .absolute()
        .inset(0.0)
        .accessibility_modal()
        .child(scrim)
        .child(place)
}
