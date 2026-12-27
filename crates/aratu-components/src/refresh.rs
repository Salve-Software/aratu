//! Content that is pulled down to load it again.

use std::cell::Cell;
use std::f32::consts::TAU;
use std::rc::Rc;

use aratu_ui::{
    Element, Haptic, Ignorable, IntoProp, Phrase, Rgba, Shadow, Signal, Spring, column, effect,
    haptic, icon, memo, repeat, row, show, signal, spring, spring_from, stop_animation, text_scale,
    unowned, untrack,
};

use crate::progress::{ARC, clockwise};
use crate::theme;

const FAR_ENOUGH: f32 = 64.0;
const SIZE: f32 = 40.0;
const GAP: f32 = (FAR_ENOUGH - SIZE) / 2.0;
const TURN_SECONDS: f32 = 0.8;
const MOTION: Spring = Spring::new(3.0, 1.0);
const CONTENT_FOLLOWS: bool = cfg!(target_os = "ios");

/// Content to pull that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Refreshable {
    content: Element,
    is_loading: Signal<bool>,
    on_refresh: Box<dyn Fn()>,
    look: Look,
}

#[derive(Clone)]
struct Look {
    color: Rc<dyn Fn() -> Rgba>,
    top: Rc<dyn Fn() -> f32>,
}

/// A scroll element or a list to pull down, which sets `is_loading` and calls `on_refresh`. An arc
/// turns until `is_loading` is cleared, also if the app sets it.
pub fn refreshable<R: Ignorable>(
    content: Element,
    is_loading: Signal<bool>,
    on_refresh: impl Fn() -> R + 'static,
) -> Refreshable {
    Refreshable {
        content,
        is_loading,
        on_refresh: Box::new(move || {
            on_refresh();
        }),
        look: Look {
            color: Rc::new(theme::accent),
            top: Rc::new(|| 0.0),
        },
    }
}

impl Refreshable {
    /// Gives what turns another color than the accent of the theme.
    pub fn color<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.look.color = color.into_reader().into();
        self
    }

    /// Shows it this far below the top, for content that goes under a header.
    pub fn top<Kind>(mut self, top: impl IntoProp<f32, Kind>) -> Self {
        self.look.top = top.into_reader().into();
        self
    }
}

impl From<Refreshable> for Element {
    #[track_caller]
    fn from(refreshable: Refreshable) -> Self {
        let Refreshable {
            content,
            is_loading,
            on_refresh,
            look,
        } = refreshable;
        let rest = move || if is_loading.get() { FAR_ENOUGH } else { 0.0 };
        let (pull, shown, held) = (signal(0.0), signal(untrack(rest)), signal(untrack(rest)));
        let is_let_go = follow_pull(pull, shown, is_loading, on_refresh);
        effect(move || {
            let (to, is_let_go) = (rest(), is_let_go.take());
            for place in [shown, held] {
                if is_let_go {
                    spring_from(place, to, 0.0, MOTION);
                } else {
                    spring(place, to, MOTION);
                }
            }
        });
        let content = content.flex(1.0).pull(pull);
        let content = if CONTENT_FOLLOWS {
            content.offset(move || [0.0, held.get()])
        } else {
            content
        };
        let is_seen = memo(move || is_loading.get() || shown.get() > 0.0);
        let turning = move || indicator(shown, is_loading, look.clone());
        let above = show(move || is_seen.get(), turning);
        column()
            .fill()
            .min_height(0.0)
            .shrink(1.0)
            .clip()
            .child(content)
            .child(above.absolute().top(0.0).left(0.0).right(0.0))
    }
}

// Returns whether a finger that pulled far enough is why it loads.
fn follow_pull(
    pull: Signal<f32>,
    shown: Signal<f32>,
    is_loading: Signal<bool>,
    on_refresh: impl Fn() + 'static,
) -> Rc<Cell<bool>> {
    let last = Cell::new(0.0);
    let is_let_go = Rc::new(Cell::new(false));
    let lets_go = Rc::clone(&is_let_go);
    effect(move || {
        let distance = pull.get();
        let before = last.replace(distance);
        if is_loading.get_untracked() {
            return;
        }
        if before < FAR_ENOUGH && distance >= FAR_ENOUGH {
            haptic(Haptic::Light);
        }
        if distance > 0.0 {
            stop_animation(shown);
            shown.set(distance);
        } else if before >= FAR_ENOUGH {
            lets_go.set(true);
            is_loading.set(true);
            unowned(&on_refresh);
        } else if before > 0.0 {
            spring_from(shown, 0.0, 0.0, MOTION);
        }
    });
    is_let_go
}

fn indicator(shown: Signal<f32>, is_loading: Signal<bool>, look: Look) -> Element {
    let Look { color, top } = look;
    let turn = signal(0.0);
    effect(move || {
        if is_loading.get() {
            repeat(turn, TAU, TURN_SECONDS);
        } else {
            stop_animation(turn);
        }
    });
    let progress = move || (shown.get() / FAR_ENOUGH).clamp(0.0, 1.0);
    let arc = icon(ARC)
        .font_size(24.0)
        .color(move || color())
        .scale(move || 1.0 / text_scale())
        .opacity(move || progress().powi(3))
        .rotation(move || turn.get() + progress() * TAU * 0.75)
        .accessibility_label(|| Phrase::Loading.text());
    let bubble = row()
        .size(SIZE, SIZE)
        .radius(SIZE / 2.0)
        .center()
        .child(clockwise(arc));
    let bubble = if CONTENT_FOLLOWS {
        bubble
    } else {
        let shadow = Shadow {
            color: Rgba::new(0, 0, 0, 60),
            blur: 10.0,
            offset: [0.0, 2.0],
            spread: 0.0,
        };
        let bubble = bubble.background(theme::surface);
        bubble.border(1.0, theme::border).shadow(shadow)
    };
    row()
        .center()
        .offset(move || [0.0, top() + shown.get() - SIZE - GAP])
        .child(bubble)
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, list, row, scroll, text};

    use super::*;

    struct Inbox {
        app: Headless,
        is_loading: Signal<bool>,
        calls: Rc<Cell<u32>>,
    }

    fn inbox() -> Inbox {
        let (is_loading, calls) = (signal(false), Rc::new(Cell::new(0)));
        let counted = Rc::clone(&calls);
        let app = Headless::new(400.0, 600.0, 1.0, move || {
            let row = |index: Signal<usize>| text(move || format!("Row {}", index.get()));
            let on_refresh = move || counted.set(counted.get() + 1);
            refreshable(list(30, 40.0, row), is_loading, on_refresh).into()
        });
        Inbox {
            app,
            is_loading,
            calls,
        }
    }

    #[test]
    fn nothing_turns_after_an_answer_that_came_at_once() {
        let mut inbox = inbox();
        inbox.is_loading.set(true);
        inbox.is_loading.set(false);
        inbox.app.settle();
        assert!(inbox.app.find("Loading").is_none());
    }

    #[test]
    fn a_long_pull_loads_the_content_again() {
        let mut inbox = inbox();
        assert!(inbox.app.find("Loading").is_none());
        inbox.app.drag([200.0, 100.0], [200.0, 300.0], 0.5);
        assert_eq!((inbox.is_loading.get(), inbox.calls.get()), (true, 1));
        inbox.app.advance(1.0);
        let shown = inbox.app.find("Loading").expect("the indicator");
        assert!(shown.frame[1] > 0.0, "at rest under the edge: {shown:?}");

        inbox.app.drag([200.0, 100.0], [200.0, 300.0], 0.5);
        assert_eq!(inbox.calls.get(), 1, "it is loading already");
        inbox.is_loading.set(false);
        inbox.app.settle();
        assert!(inbox.app.find("Loading").is_none());
        inbox.app.drag([200.0, 100.0], [200.0, 300.0], 0.5);
        assert_eq!(inbox.calls.get(), 2);
    }

    #[test]
    fn a_short_pull_or_one_taken_back_loads_nothing() {
        let mut inbox = inbox();
        inbox.app.drag([200.0, 100.0], [200.0, 150.0], 0.5);
        inbox.app.settle();
        assert_eq!((inbox.is_loading.get(), inbox.calls.get()), (false, 0));
        assert!(inbox.app.find("Loading").is_none(), "it went back up");
        inbox.app.drag([200.0, 300.0], [200.0, 100.0], 0.5);
        inbox.app.settle();
        assert_eq!(inbox.calls.get(), 0, "scrolled");
    }

    #[test]
    fn loading_that_the_app_starts_shows_the_indicator() {
        let mut inbox = inbox();
        inbox.is_loading.set(true);
        inbox.app.advance(1.0);
        assert!(inbox.app.find("Loading").is_some());
        assert_eq!(inbox.calls.get(), 0);
    }

    #[test]
    fn it_turns_in_the_color_and_at_the_place_that_the_app_gives() {
        let (header, red) = (signal(80.0), Rgba::rgb(255, 0, 0));
        let mut app = Headless::new(400.0, 600.0, 1.0, move || {
            let content = refreshable(scroll(), signal(true), || {});
            content.color(red).top(header).into()
        });
        let middle = |app: &Headless| {
            let [_, y, _, height] = app.find("Loading").expect("it is loading").frame;
            (y + height / 2.0).round()
        };
        app.advance(2.0);
        assert_eq!(middle(&app), 80.0 + FAR_ENOUGH / 2.0);
        let picture = app.picture();
        let is_red = |pixel: &[u8]| pixel == [255, 0, 0, 255];
        assert!(picture.pixels().chunks_exact(4).any(is_red));
        header.set(100.0);
        app.advance(0.1);
        assert_eq!(middle(&app), 100.0 + FAR_ENOUGH / 2.0);
    }

    #[test]
    fn it_takes_what_a_header_leaves_free() {
        let app = Headless::new(400.0, 600.0, 1.0, || {
            let row_at = |index: Signal<usize>| text(move || format!("Row {}", index.get()));
            let rows = list(30, 40.0, row_at).position(signal(9_999.0));
            let content = refreshable(rows, signal(false), || {});
            let header = row().height(60.0).shrink(0.0);
            column().fill().child(header).child(content)
        });
        let last = app.find("Row 29").expect("the last row");
        assert_eq!(last.frame[1] + last.frame[3], 600.0);
    }
}
