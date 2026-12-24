//! A sheet that comes up from the bottom of the window.

use std::rc::Rc;

use aratu_ui::{
    Corners, Element, Insets, Justify, Pan, PanAxis, PanPhase, Rgba, Shadow, Signal, Spring,
    column, effect, on_back, overlay, provide_safe_area, row, signal, spring, spring_from,
    stop_animation, untrack, window_safe_area, window_size,
};

use crate::theme;

const MAX_WIDTH: f32 = 560.0;
const TOP_MARGIN: f32 = 12.0;
const MOTION: Spring = Spring::new(3.2, 1.0);
const PROJECTION_SECONDS: f32 = 0.2;
const RESISTANCE: f32 = 0.08;
pub(crate) const SCRIM: Rgba = Rgba::rgb(0, 0, 0);
pub(crate) const SCRIM_OPACITY: f32 = 0.45;

/// A sheet that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Sheet {
    is_open: Signal<bool>,
    content: Rc<dyn Fn() -> Element>,
    is_dismissible: bool,
}

/// Content in a sheet over the app, while `is_open` is true. A drag, a tap outside and going back
/// close it. It can be anywhere in the tree, where it takes no space.
pub fn sheet(is_open: Signal<bool>, content: impl Fn() -> Element + 'static) -> Sheet {
    Sheet {
        is_open,
        content: Rc::new(content),
        is_dismissible: true,
    }
}

impl Sheet {
    /// Leaves closing the sheet to its content.
    pub fn not_dismissible(mut self) -> Self {
        self.is_dismissible = false;
        self
    }
}

impl From<Sheet> for Element {
    #[track_caller]
    fn from(sheet: Sheet) -> Self {
        let is_open = sheet.is_open;
        let hidden = signal(if is_open.get_untracked() { 0.0 } else { 1.0 });
        effect(move || {
            let target = if is_open.get() { 0.0 } else { 1.0 };
            if untrack(|| hidden.get()) != target {
                spring(hidden, target, MOTION);
            }
        });
        let is_mounted = aratu_ui::memo(move || is_open.get() || hidden.get() < 1.0);
        overlay(move || is_mounted.get(), move || open_sheet(&sheet, hidden))
    }
}

fn open_sheet(sheet: &Sheet, hidden: Signal<f32>) -> Element {
    let (is_open, is_dismissible) = (sheet.is_open, sheet.is_dismissible);
    let dismiss = move || {
        if is_dismissible {
            is_open.set(false);
        }
    };
    on_back(move || is_open.get(), dismiss);
    provide_safe_area(Insets::default);
    let scrim = row()
        .absolute()
        .inset(0.0)
        .background(SCRIM)
        .opacity(move || (1.0 - hidden.get()).clamp(0.0, 1.0) * SCRIM_OPACITY)
        .on_tap(dismiss)
        .accessibility_hidden();
    let handle = row().size(36.0, 5.0).radius(2.5).background(theme::border);
    let grip = row()
        .height(22.0)
        .shrink(0.0)
        .center()
        .children(is_dismissible.then_some(handle));
    let panel = column()
        .flex(1.0)
        .max_width(MAX_WIDTH)
        .max_height(|| window_size()[1] - window_safe_area().top - TOP_MARGIN)
        .radius(24.0)
        .corners(Corners::TOP)
        .background(theme::surface)
        .shadow(Shadow {
            color: Rgba::new(0, 0, 0, 50),
            blur: 28.0,
            offset: [0.0, -2.0],
            spread: 0.0,
        })
        .padding_edges(|| {
            let covered = window_safe_area().bottom;
            Insets::horizontal(20.0) + Insets::bottom(covered + 20.0)
        })
        .slide(move || [0.0, hidden.get()])
        .on_pan(PanAxis::Vertical, drag(hidden, is_open, is_dismissible))
        .child(grip)
        .child((sheet.content)());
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

fn drag(hidden: Signal<f32>, is_open: Signal<bool>, is_dismissible: bool) -> impl FnMut(Pan) {
    let mut start = None;
    move |pan| {
        let from = *start.get_or_insert_with(|| {
            stop_animation(hidden);
            hidden.get_untracked()
        });
        let height = pan.size[1].max(1.0);
        let (by, speed) = (pan.by[1] / height, pan.speed[1] / height);
        let held = if !is_dismissible {
            from + by * RESISTANCE
        } else if from + by < 0.0 {
            (from + by) * RESISTANCE
        } else {
            from + by
        };
        if pan.phase == PanPhase::Moved {
            return hidden.set(held);
        }
        start = None;
        let closes = is_dismissible
            && pan.phase == PanPhase::Released
            && held + speed * PROJECTION_SECONDS > 0.5;
        spring_from(hidden, if closes { 1.0 } else { 0.0 }, speed, MOTION);
        if closes {
            is_open.set(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, text};

    use super::*;

    fn app(is_open: Signal<bool>) -> Headless {
        Headless::new(400.0, 800.0, 1.0, move || {
            let content = || column().height(200.0).child(text("Options"));
            column()
                .fill()
                .child(text("App"))
                .child(sheet(is_open, content))
        })
    }

    #[test]
    fn a_sheet_opens_at_the_bottom_and_hides_the_rest_from_readers() {
        let is_open = signal(false);
        let mut app = app(is_open);
        assert_eq!(app.read(), ["App"]);
        is_open.set(true);
        app.settle();
        assert_eq!(app.read(), ["Options"]);
        let [_, y, ..] = app.find("Options").expect("the content").frame;
        assert!((y - 580.0).abs() < 1.0, "{y}");
    }

    #[test]
    fn a_tap_outside_a_drag_and_going_back_close_it() {
        let is_open = signal(false);
        let mut app = app(is_open);
        let closers: [fn(&mut Headless); 3] = [
            |app| app.tap_at(200.0, 100.0),
            |app| app.drag([200.0, 600.0], [200.0, 760.0], 0.2),
            |app| assert!(app.go_back()),
        ];
        for close in closers {
            is_open.set(true);
            app.settle();
            close(&mut app);
            assert!(!is_open.get());
            app.settle();
            assert_eq!(app.read(), ["App"]);
        }
    }

    #[test]
    fn a_short_drag_leaves_it_open() {
        let is_open = signal(true);
        let mut app = app(is_open);
        app.settle();
        app.drag([200.0, 600.0], [200.0, 640.0], 0.5);
        app.settle();
        assert!(is_open.get());
        assert_eq!(app.read(), ["Options"]);
    }

    #[test]
    fn a_sheet_that_is_grabbed_on_its_way_goes_with_the_finger() {
        let is_open = signal(false);
        let mut app = app(is_open);
        is_open.set(true);
        app.advance(0.12);
        let top = |app: &Headless| app.find("Options").expect("the content").frame[1];
        let before = top(&app);
        assert!(before > 600.0, "it is on its way: {before}");
        app.drag([200.0, 780.0], [200.0, 768.0], 0.02);
        let held = top(&app);
        assert!((held - before).abs() < 30.0, "from {before} to {held}");
    }
}
