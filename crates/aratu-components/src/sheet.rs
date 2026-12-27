//! A sheet that comes up from the bottom of the window.

pub(crate) mod look;
mod place;
mod places;
mod rise;
mod shape;
mod stack;
#[cfg(test)]
mod tests;

use std::rc::Rc;

use aratu_ui::{
    Corners, Element, HitTest, Insets, IntoProp, Justify, Material, PanAxis, Rgba, Signal, column,
    memo, on_back, overlay, prefers_reduced_motion, provide_safe_area, row, show, system_bars,
    untrack, window_safe_area,
};

use crate::theme;
use look::SheetLook;
use rise::{MAX_WIDTH, Rise};

pub(crate) const SCRIM: Rgba = Rgba::rgb(0, 0, 0);
pub(crate) const SCRIM_OPACITY: f32 = 0.45;

type Read<T> = Rc<dyn Fn() -> T>;

pub(crate) fn keyboard_height() -> f32 {
    (window_safe_area().bottom - system_bars().bottom).max(0.0)
}

/// A sheet that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Sheet {
    is_open: Signal<bool>,
    content: Rc<dyn Fn() -> Element>,
    is_dismissible: bool,
    is_padded: bool,
    stops: Rc<[f32]>,
    stop: Option<Signal<usize>>,
    dress: Dress,
}

#[derive(Clone)]
struct Dress {
    look: SheetLook,
    background: Read<Rgba>,
    material: Option<Read<Material>>,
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
        dress: Dress {
            look: SheetLook::default(),
            background: Rc::new(theme::surface),
            material: None,
        },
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

    pub fn look(mut self, look: SheetLook) -> Self {
        self.dress.look = look;
        self
    }

    /// Sets its color, which is that of the surfaces of the theme if this is not called.
    pub fn background<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.dress.background = color.into_reader().into();
        self
    }

    /// Shows a material of the system behind it. Its color comes over that at its whole height, and
    /// is what shows where the system has no material.
    pub fn material<Kind>(mut self, material: impl IntoProp<Material, Kind>) -> Self {
        self.dress.material = Some(material.into_reader().into());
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
            dress,
        } = sheet;
        let rise = Rc::new(Rise::new(is_open, is_dismissible, stops, stop, dress.look));
        rise.follow_signals();
        let hidden = rise.hidden;
        let is_mounted = memo(move || is_open.get() || hidden.get() < 1.0);
        overlay(is_mounted, move || {
            open_sheet(&rise, &dress, is_padded, &*content)
        })
    }
}

fn covered() -> Insets {
    Insets::bottom(window_safe_area().bottom)
}

fn open_sheet(
    rise: &Rc<Rise>,
    dress: &Dress,
    is_padded: bool,
    content: &dyn Fn() -> Element,
) -> Element {
    let (is_open, is_dismissible) = (rise.is_open, rise.is_dismissible);
    let look = dress.look;
    let dismiss = move || {
        if is_dismissible {
            is_open.set(false);
        }
    };
    on_back(move || is_open.get(), dismiss);
    if untrack(prefers_reduced_motion) {
        rise.stand_still();
    }
    rise.join_open_sheets();
    provide_safe_area(move || {
        if is_padded {
            Insets::default()
        } else {
            covered()
        }
    });
    let scrim = {
        let rise = Rc::clone(rise);
        let scrim = row().absolute().inset(0.0).background(look.scrim);
        scrim.opacity(move || rise.dims_app())
    };
    let outside = row()
        .absolute()
        .inset(0.0)
        .on_tap(dismiss)
        .accessibility_hidden()
        .child(scrim);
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
    let under_window = {
        let rise = Rc::clone(rise);
        memo(move || Insets::bottom(rise.under_window()))
    };
    let inside = column()
        .flex(1.0)
        .padding_edges(move || {
            let own = Insets::horizontal(20.0) + Insets::bottom(20.0);
            if is_padded {
                own + covered() + under_window.get()
            } else {
                under_window.get()
            }
        })
        .children(look.has_handle.then_some(grip))
        .child(content);
    let place = row()
        .absolute()
        .left(0.0)
        .right(0.0)
        .bottom(0.0)
        .justify(Justify::Center)
        .child(panel(rise, dress, inside));
    let seen = Rc::clone(rise);
    let is_seen = memo(move || seen.is_in_sight());
    column()
        .absolute()
        .inset(0.0)
        .hit_test(move || {
            if is_seen.get() {
                HitTest::Boxes
            } else {
                HitTest::Nothing
            }
        })
        .accessibility_modal()
        .child(outside)
        .child(place)
}

fn panel(rise: &Rc<Rise>, dress: &Dress, mut inside: Element) -> Element {
    let look = dress.look;
    let rise = || Rc::clone(rise);
    if look.margin > 0.0 {
        inside = round(inside, &look).clip();
    }
    let color = Rc::clone(&dress.background);
    let mut panel = column();
    if let Some(material) = &dress.material {
        let (material, color, rise) = (Rc::clone(material), Rc::clone(&color), rise());
        panel = panel.material(move || material());
        inside = inside.background(move || {
            let color = color();
            let opacity = f32::from(color.0[3]) / 255.0;
            color.with_opacity(opacity * rise.wholeness())
        });
    }
    let (sized, limited, lowered) = (rise(), rise(), rise());
    let (scaled, dragged, dragged_inside) = (rise(), rise(), rise());
    let panel = round(panel, &look)
        .flex(1.0)
        .max_width(MAX_WIDTH)
        .max_height(move || limited.whole_height() + limited.sunken())
        .background(move || color())
        .measure(sized.panel)
        .on_pan(PanAxis::Vertical, move |pan| dragged.pan(pan))
        .on_inner_drag(move |drag| dragged_inside.take_inner_drag(drag))
        .child(inside)
        .children(look.recedes.then(|| shade(rise())));
    let panel = match look.shadow {
        Some(shadow) => panel.shadow(shadow),
        None => panel,
    };
    let panel = theme::outlined_for_contrast(panel);
    let (hidden, slid) = (sized.hidden, rise());
    let panel = if slid.places.are_still() {
        let faded = rise();
        let panel = panel.opacity(move || faded.faded());
        panel.slide(move || [0.0, slid.places.away()])
    } else {
        panel.slide(move || [0.0, hidden.get()])
    };
    let below = move || lowered.places.away() * lowered.shadow_over_top();
    let panel = if look.margin > 0.0 || look.recedes {
        let lowered = rise();
        panel
            .offset(move || [0.0, lowered.lowered() + below()])
            .scale(move || scaled.scale())
    } else if look.shadow.is_some() {
        panel.offset(move || [0.0, below()])
    } else {
        panel
    };
    if sized.stops.is_empty() {
        return panel;
    }
    panel.height(move || sized.height() + sized.sunken())
}

fn round(element: Element, look: &SheetLook) -> Element {
    let element = element.radius(look.radius);
    element.corner_radius(Corners::BOTTOM, look.bottom_radius)
}

fn shade(rise: Rc<Rise>) -> Element {
    let is_shaded = {
        let rise = Rc::clone(&rise);
        memo(move || rise.is_shaded() > 0.0)
    };
    let shade = move || {
        let rise = Rc::clone(&rise);
        let shade = row().fill().background(stack::shade);
        round(shade, &rise.look).opacity(move || rise.is_shaded())
    };
    show(is_shaded, shade).absolute().inset(0.0)
}
