use std::time::Duration;

use aratu_ui::{
    Curve, Element, Memo, PanPhase, Pinch, Rgba, Scope, Signal, TapPosition, TouchPhase, after,
    animate, batch, column, effect, fling, light_dark, memo, scope, scroll, scroll_to, signal,
    stop_animation, untrack,
};

use crate::Document;
use crate::paper::paper;
use crate::sheets::{Sheets, View};

const DESK: Rgba = Rgba::hex(0xe4e7ea);
const DESK_IN_THE_DARK: Rgba = Rgba::hex(0x17191b);
const THUMB: Rgba = Rgba::hex(0x7a828a);
const NEAREST: f32 = 6.0;
const OF_TWO_TAPS: f32 = 2.5;
const RESISTANCE: f32 = 0.35;
const BETWEEN_LOOKS: Duration = Duration::from_millis(80);
const SLOW: f64 = 60.0;
const MOTION: (f32, Curve) = (0.3, Curve::EASE_OUT);
const VIEWS_BEFORE_IT_COMES: f32 = 0.75;
const VIEWS_BEFORE_IT_GOES: f32 = 1.5;

/// The pages of a document that is being described. It becomes an element when it is given to a parent.
#[must_use = "a document is not shown until it is a child of an element"]
pub struct PdfView {
    document: Document,
    page: Option<Signal<usize>>,
}

/// Shows the pages of a document one under the other. It fills the element that it is in. A finger scrolls them, two
/// zoom, and so do two quick taps. What is near is drawn again, so it is sharp.
pub fn pdf(document: &Document) -> PdfView {
    PdfView {
        document: document.clone(),
        page: None,
    }
}

impl PdfView {
    /// Tells a signal which page is in sight, from 0 on. Setting it goes to that page.
    pub fn page(mut self, page: Signal<usize>) -> Self {
        self.page = Some(page);
        self
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Pin {
    on_pages: [f64; 2],
    on_view: [f32; 2],
}

#[derive(Clone, Copy, PartialEq)]
struct Held {
    zoom: f32,
    on_pages: [f64; 2],
}

#[derive(Clone, Copy)]
pub(crate) struct Viewer {
    pub(crate) sheets: Memo<Sheets>,
    pub(crate) zoom: Signal<f32>,
    pub(crate) looks: Signal<u32>,
    scrolled: [Signal<f64>; 2],
    room: Signal<[f32; 2]>,
    pin: Signal<Option<Pin>>,
    held: Signal<Option<Held>>,
}

impl Viewer {
    fn new(document: &Document) -> Self {
        let room = signal([0.0; 2]);
        let document = document.clone();
        let viewer = Self {
            sheets: memo(move || Sheets::new(&document, room.get()[0])),
            zoom: signal(1.0),
            looks: signal(0),
            scrolled: [signal(0.0), signal(0.0)],
            room,
            pin: signal(None),
            held: signal(None),
        };
        effect(move || {
            let zoom = viewer.zoom.get();
            if let Some(pin) = viewer.pin.get_untracked() {
                viewer.put(pin, zoom);
            }
        });
        viewer.look_again_as_it_rests();
        viewer
    }

    pub(crate) fn view(self) -> View {
        View {
            scrolled: self.scrolled.map(Signal::get),
            room: self.room.get(),
            zoom: self.zoom.get(),
        }
    }

    fn put(self, pin: Pin, zoom: f32) {
        for axis in [0, 1] {
            let there = pin.on_pages[axis] * f64::from(zoom) - f64::from(pin.on_view[axis]);
            self.scrolled[axis].set(there);
        }
    }

    fn on_pages(self, on_view: [f32; 2]) -> [f64; 2] {
        let view = untrack(|| self.view());
        [0, 1].map(|axis| (view.scrolled[axis] + f64::from(on_view[axis])) / f64::from(view.zoom))
    }

    fn hold(self, on_view: [f32; 2]) -> Held {
        if let Some(held) = self.held.get_untracked() {
            return held;
        }
        stop_animation(self.zoom);
        let held = Held {
            zoom: self.zoom.get_untracked(),
            on_pages: self.on_pages(on_view),
        };
        self.held.set(Some(held));
        held
    }

    fn spread(self, pinch: Pinch) {
        let from = [0, 1].map(|axis| pinch.about[axis] + pinch.size[axis] / 2.0);
        let held = self.hold(from);
        let pin = Pin {
            on_pages: held.on_pages,
            on_view: [0, 1].map(|axis| from[axis] + pinch.by[axis]),
        };
        let zoom = resist(held.zoom * pinch.scale);
        batch(|| {
            self.pin.set(Some(pin));
            self.zoom.set(zoom);
            self.put(pin, zoom);
        });
        if pinch.phase == PanPhase::Moved {
            return;
        }
        self.held.set(None);
        let rests = zoom.clamp(1.0, NEAREST);
        if rests == zoom {
            self.pin.set(None);
            for axis in [0, 1] {
                fling(self.scrolled[axis], -pinch.speed[axis]);
            }
        } else {
            self.go_to(rests);
        }
    }

    fn go_to(self, zoom: f32) {
        let motion = animate(self.zoom, zoom, MOTION);
        motion.then(move || self.pin.set(None));
    }

    fn stand_still(self) {
        if stop_animation(self.zoom) {
            self.pin.set(None);
            let zoom = self.zoom.get_untracked();
            self.zoom.set(zoom.clamp(1.0, NEAREST));
        }
    }

    fn tapped_twice(self, tap: TapPosition) {
        let on_view = [0, 1].map(|axis| tap.about[axis] + tap.size[axis] / 2.0);
        let is_near = self.zoom.get_untracked() > 1.01;
        self.pin.set(Some(Pin {
            on_pages: self.on_pages(on_view),
            on_view,
        }));
        self.go_to(if is_near { 1.0 } else { OF_TWO_TAPS });
    }

    // While the pages fly by nobody can read them, and to draw each part again would only take power. An effect ends
    // its timers as it runs again, so these are of a scope beside it.
    fn look_again_as_it_rests(self) {
        let (is_waiting, before) = (signal(false), signal([0.0; 2]));
        let look = move || {
            let now = self.scrolled.map(Signal::get_untracked);
            let was = before.get_untracked();
            before.set(now);
            let is_slow = (now[0] - was[0]).hypot(now[1] - was[1]) < SLOW;
            if is_slow && self.held.get_untracked().is_none() {
                self.looks.update(|looks| *looks = looks.wrapping_add(1));
            }
            is_waiting.set(!is_slow);
            is_slow
        };
        let (timers, ()) = scope(|| ());
        effect(move || {
            self.view();
            if !is_waiting.get_untracked() {
                is_waiting.set(true);
                wait_and(timers, look);
            }
        });
    }

    fn pages_near_sight(self) -> Memo<Vec<usize>> {
        let mut near = Vec::new();
        memo(move || {
            let view = self.view();
            self.sheets.with(|sheets| {
                let within = |part: f32| sheets.pages_within(view, part * view.room[1]);
                let stay = within(VIEWS_BEFORE_IT_GOES);
                near.retain(|page| stay.contains(page));
                let come = within(VIEWS_BEFORE_IT_COMES).filter(|page| !near.contains(page));
                near.extend(come.collect::<Vec<_>>());
                near.sort_unstable();
            });
            near.clone()
        })
    }

    fn start_under_a_bar(self) -> Signal<f64> {
        let start = signal(0.0);
        effect(move || start.set(self.scrolled[1].get().min(start.get_untracked())));
        start
    }

    fn follow(self, document: &Document, page: Option<Signal<usize>>) {
        let in_sight = memo(move || {
            let view = self.view();
            self.sheets.with(|sheets| sheets.page_in_sight(view))
        });
        let document = document.clone();
        effect(move || document.look_at(in_sight.get()));
        let Some(page) = page else { return };
        let start = self.start_under_a_bar();
        let told = signal(0);
        effect(move || {
            let now = in_sight.get();
            if told.get_untracked() != now {
                told.set(now);
                page.set(now);
            }
        });
        effect(move || {
            let wanted = page.get();
            let is_ready = self.room.get()[1] > 0.0;
            if !is_ready || told.get_untracked() == wanted {
                return;
            }
            told.set(wanted);
            untrack(|| {
                self.stand_still();
                let down = self.sheets.with(|sheets| sheets.of(wanted).top);
                let down = down * f64::from(self.zoom.get());
                scroll_to(self.scrolled[1], down + start.get());
            });
        });
    }
}

fn wait_and(timers: Scope, look: impl Fn() -> bool + Copy + 'static) {
    let look_later = move || {
        after(BETWEEN_LOOKS, move || {
            if !look() {
                wait_and(timers, look);
            }
        })
    };
    timers.run(look_later);
}

fn resist(zoom: f32) -> f32 {
    let fits = zoom.clamp(1.0, NEAREST);
    fits * (zoom / fits).powf(RESISTANCE)
}

impl From<PdfView> for Element {
    fn from(view: PdfView) -> Self {
        let PdfView { document, page } = view;
        let viewer = Viewer::new(&document);
        viewer.follow(&document, page);
        let near = viewer.pages_near_sight();
        let size = move |side: usize| {
            move || viewer.sheets.with(|sheets| sheets.size()[side]) * viewer.zoom.get()
        };
        let sheets = column()
            .width(size(0))
            .height(size(1))
            .shrink(0.0)
            .each_value(
                move || near.get(),
                move |page| paper(&document, viewer, page),
            );
        scroll()
            .both_ways()
            .fill()
            .left_to_right()
            .background(light_dark(DESK, DESK_IN_THE_DARK))
            .scroll_indicator(THUMB)
            .scroll_indicator_across(THUMB)
            .position(viewer.scrolled[1])
            .position_across(viewer.scrolled[0])
            .measure(viewer.room)
            .on_touch_within(move |touch| {
                if touch.phase == TouchPhase::Began {
                    viewer.stand_still();
                }
                false
            })
            .on_pinch(move |pinch| viewer.spread(pinch))
            .on_double_tap(move |tap| viewer.tapped_twice(tap))
            .child(sheets)
    }
}
