use aratu_reactive::{Signal, batch, signal};

use crate::host::gestures::pans::{Pan, PanAxis, PanPhase};
use crate::host::gestures::targets::TapPosition;
use crate::host::pinches::Pinch;
use crate::{Element, Spring, spring, spring_from, stop_animation};

const DOUBLE_TAP_SCALE: f32 = 2.5;
const OVERPAN_FRACTION: f32 = 0.55;
const OVERSCALE_POWER: f32 = 0.35;
const PROJECTION_SECONDS: f32 = 0.2;
const EDGE_TOLERANCE: f32 = 0.5;

fn motion() -> Spring {
    Spring::new(2.5, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ZoomState {
    offset: [f32; 2],
    scale: f32,
}

impl ZoomState {
    const AT_REST: Self = Self {
        offset: [0.0, 0.0],
        scale: 1.0,
    };

    fn scaled_about(self, about: [f32; 2], size: f32) -> Self {
        let by = size / self.scale;
        let keep = |axis: usize| about[axis] - (about[axis] - self.offset[axis]) * by;
        Self {
            offset: [keep(0), keep(1)],
            scale: size,
        }
    }

    fn moved(self, by: [f32; 2]) -> Self {
        let offset = [0, 1].map(|axis| self.offset[axis] + by[axis]);
        Self { offset, ..self }
    }

    fn overflow(self, place: [f32; 2]) -> [f32; 2] {
        place.map(|side| (side * (self.scale - 1.0) / 2.0).max(0.0))
    }

    fn can_move(self, travel: [f32; 2], place: [f32; 2]) -> bool {
        let axis = usize::from(travel[1].abs() > travel[0].abs());
        let room = self.overflow(place)[axis];
        if travel[axis] > 0.0 {
            self.offset[axis] < room - EDGE_TOLERANCE
        } else {
            self.offset[axis] > -room + EDGE_TOLERANCE
        }
    }

    fn clamped(self, place: [f32; 2]) -> Self {
        let room = self.overflow(place);
        let offset = [0, 1].map(|axis| self.offset[axis].clamp(-room[axis], room[axis]));
        Self { offset, ..self }
    }

    fn with_resistance(self, place: [f32; 2]) -> Self {
        let inside = self.clamped(place);
        let offset = [0, 1].map(|axis| {
            let past = self.offset[axis] - inside.offset[axis];
            let shows = 1.0 - 1.0 / (past.abs() * OVERPAN_FRACTION / place[axis].max(1.0) + 1.0);
            inside.offset[axis] + (shows * place[axis]).copysign(past)
        });
        Self { offset, ..self }
    }
}

fn resist(size: f32, most: f32) -> f32 {
    let fits = size.clamp(1.0, most);
    fits * (size / fits).powf(OVERSCALE_POWER)
}

#[derive(Clone, Copy)]
struct Zoom {
    offset: [Signal<f32>; 2],
    scale: Signal<f32>,
    grabbed: Signal<Option<ZoomState>>,
    frame_size: Signal<[f32; 2]>,
    max: f32,
}

impl Zoom {
    fn state(self) -> ZoomState {
        ZoomState {
            offset: self.offset.map(Signal::get_untracked),
            scale: self.scale.get_untracked(),
        }
    }

    fn grab(self) -> ZoomState {
        if let Some(pose) = self.grabbed.get_untracked() {
            return pose;
        }
        for moving in [self.offset[0], self.offset[1], self.scale] {
            stop_animation(moving);
        }
        let pose = self.state();
        self.grabbed.set(Some(pose));
        pose
    }

    fn show(self, pose: ZoomState) {
        batch(|| {
            self.offset[0].set(pose.offset[0]);
            self.offset[1].set(pose.offset[1]);
            self.scale.set(pose.scale);
        });
    }

    fn release(self, pose: ZoomState, speed: [f32; 2], place: [f32; 2]) {
        self.grabbed.set(None);
        let thrown = speed.map(|speed| speed * PROJECTION_SECONDS);
        let rest = pose.moved(thrown).clamped(place);
        for axis in [0, 1] {
            let to = rest.offset[axis];
            spring_from(self.offset[axis], to, speed[axis], motion());
        }
        if self.scale.get_untracked() != rest.scale {
            spring_from(self.scale, rest.scale, 0.0, motion());
        }
    }

    fn go_to(self, rest: ZoomState) {
        self.grabbed.set(None);
        for axis in [0, 1] {
            spring(self.offset[axis], rest.offset[axis], motion());
        }
        spring(self.scale, rest.scale, motion());
    }

    fn can_pan(self, travel: [f32; 2]) -> bool {
        let pose = self.state();
        pose.scale > 1.01 && pose.can_move(travel, self.frame_size.get_untracked())
    }

    fn pinched(self, pinch: Pinch) {
        self.frame_size.set(pinch.size);
        let from = self.grab();
        let size = resist(from.scale * pinch.scale, self.max);
        let now = from.scaled_about(pinch.about, size).moved(pinch.by);
        match pinch.phase {
            PanPhase::Moved => self.show(now),
            PanPhase::Released => {
                let middle = [0, 1].map(|axis| pinch.about[axis] + pinch.by[axis]);
                let rest = now.scaled_about(middle, size.clamp(1.0, self.max));
                self.release(rest, pinch.speed, pinch.size);
            }
            PanPhase::Cancelled => self.release(from, [0.0, 0.0], pinch.size),
        }
    }

    fn panned(self, pan: Pan) {
        self.frame_size.set(pan.size);
        let from = self.grab();
        let now = from.moved(pan.by);
        match pan.phase {
            PanPhase::Moved => self.show(now.with_resistance(pan.size)),
            PanPhase::Released => self.release(now, pan.speed, pan.size),
            PanPhase::Cancelled => self.release(from, [0.0, 0.0], pan.size),
        }
    }

    fn double_tapped(self, tap: TapPosition) {
        self.frame_size.set(tap.size);
        let now = self.state();
        let to = if now.scale > 1.01 {
            ZoomState::AT_REST
        } else {
            now.scaled_about(tap.about, DOUBLE_TAP_SCALE.min(self.max))
        };
        self.go_to(to.clamped(tap.size));
    }
}

impl Element {
    /// Zooms the element up to `most` times with a pinch or a double tap, and pans it while zoomed.
    pub fn zoomable(self, most: f32) -> Self {
        let zoom = Zoom {
            offset: [signal(0.0), signal(0.0)],
            scale: signal(1.0),
            grabbed: signal(None),
            frame_size: signal([0.0, 0.0]),
            max: most.max(1.0),
        };
        self.offset(move || zoom.offset.map(Signal::get))
            .scale(move || zoom.scale.get())
            .on_pinch(move |pinch| zoom.pinched(pinch))
            .on_double_tap(move |tap| zoom.double_tapped(tap))
            .on_pan_if(
                PanAxis::Any,
                move |travel| zoom.can_pan(travel),
                move |pan| zoom.panned(pan),
            )
    }
}

#[cfg(test)]
mod tests {
    use crate::{Element, Headless, Rgba, column, row, scroll};

    const INK: Rgba = Rgba::rgb(10, 20, 30);

    fn photo() -> Element {
        let photo = row().size(200.0, 100.0).shrink(0.0).background(INK);
        photo.zoomable(4.0)
    }

    fn viewer() -> Headless {
        Headless::new(400.0, 400.0, 1.0, || {
            column().fill().center().child(photo())
        })
    }

    fn frame(app: &Headless) -> [f32; 4] {
        let scene = app.scene();
        let layers = scene.order().iter().map(|layer| &scene[*layer]);
        let shown = layers.flat_map(|layer| {
            let (place, quads) = (layer.placement(), &layer.quads);
            let quads = quads.rects().iter().zip(quads.styles());
            quads.filter_map(move |(rect, style)| {
                let [across, down] = place.offset;
                let rect = place
                    .transform
                    .bounds(rect.at(rect.x + across, rect.y + down));
                (style.fill == INK && rect.w > 0.0).then_some([rect.x, rect.y, rect.w, rect.h])
            })
        });
        shown.last().expect("the photo")
    }

    fn near(one: [f32; 4], other: [f32; 4]) -> bool {
        let mut sides = one.iter().zip(other);
        sides.all(|(one, other)| (one - other).abs() < 1.0)
    }

    #[test]
    fn two_fingers_enlarge_what_is_between_them() {
        let mut app = viewer();
        assert_eq!(frame(&app), [100.0, 150.0, 200.0, 100.0]);
        app.pinch([150.0, 175.0], [40.0, 100.0], 0.0, 0.3);
        let [x, y, width, height] = frame(&app);
        let size = width / 200.0;
        assert!((1.9..2.6).contains(&size), "{size} times");
        assert!((height / 100.0 - size).abs() < 1e-3);
        let point = [x + width * 0.25, y + height * 0.25];
        assert!(
            (point[0] - 150.0).abs() < 1.5 && (point[1] - 175.0).abs() < 1.5,
            "what was there still is: {point:?}"
        );
        app.settle();
        let rests = frame(&app);
        assert!(
            near(rests, [x, y, width, height]),
            "{rests:?} not {:?}",
            [x, y, width, height]
        );
    }

    #[test]
    fn it_comes_back_from_too_large_too_small_and_too_far() {
        let mut app = viewer();
        app.pinch([200.0, 200.0], [30.0, 390.0], 0.0, 0.3);
        assert!(frame(&app)[2] > 800.0, "past four times");
        app.settle();
        let rests = frame(&app);
        assert!(near(rests, [-200.0, 0.0, 800.0, 400.0]), "{rests:?}");

        app.drag([200.0, 200.0], [390.0, 200.0], 0.1);
        app.settle();
        assert!(near(frame(&app), [100.0, 0.0, 800.0, 400.0]), "no gap");

        app.pinch([300.0, 200.0], [190.0, 20.0], 0.0, 0.3);
        assert!(frame(&app)[2] < 200.0, "smaller than its place");
        app.settle();
        assert!(near(frame(&app), [100.0, 150.0, 200.0, 100.0]));
    }

    #[test]
    fn two_taps_go_there_and_back() {
        let mut app = viewer();
        for _ in 0..2 {
            app.tap_at(120.0, 160.0);
        }
        app.settle();
        let there = frame(&app);
        assert!((there[2] - 500.0).abs() < 1.0);
        assert!(there[0] <= 100.0 && there[0] + there[2] >= 300.0);
        app.advance(1.0);
        for _ in 0..2 {
            app.tap_at(200.0, 200.0);
        }
        app.settle();
        assert!(near(frame(&app), [100.0, 150.0, 200.0, 100.0]));
    }

    #[test]
    fn an_enlarged_photo_at_its_edge_leaves_the_finger_to_the_pages() {
        let position = crate::signal(0.0);
        let mut app = Headless::new(400.0, 400.0, 1.0, move || {
            let page = |_| {
                column()
                    .fill()
                    .shrink(0.0)
                    .child(photo().size(400.0, 400.0))
            };
            let pages = crate::horizontal_scroll().paged().position(position).fill();
            pages.children((0..3).map(page))
        });
        app.pinch([200.0, 200.0], [40.0, 120.0], 0.0, 0.3);
        app.settle();
        app.drag([200.0, 200.0], [150.0, 200.0], 0.5);
        app.settle();
        assert_eq!(position.get(), 0.0, "the photo moves");
        app.drag([380.0, 200.0], [20.0, 200.0], 0.5);
        app.settle();
        assert_eq!(position.get(), 0.0, "to its edge");
        app.advance(1.0);
        app.drag([300.0, 200.0], [100.0, 200.0], 0.5);
        app.settle();
        assert_eq!(position.get(), 400.0, "and the pages then");
    }

    #[test]
    fn a_list_scrolls_from_it_until_it_is_enlarged() {
        let mut app = Headless::new(400.0, 400.0, 1.0, || {
            let rest = (0..30).map(|_| row().height(50.0).shrink(0.0));
            scroll().fill().child(photo()).children(rest)
        });
        app.drag([100.0, 80.0], [100.0, 40.0], 0.5);
        app.settle();
        let scrolled = frame(&app)[1];
        assert!(scrolled < -20.0, "{scrolled}");
        app.drag([100.0, 40.0], [100.0, 90.0], 0.5);
        app.settle();
        app.pinch([100.0, 50.0], [40.0, 90.0], 0.0, 0.3);
        app.settle();
        let before = frame(&app);
        app.drag([100.0, 60.0], [100.0, 40.0], 0.5);
        app.settle();
        let after = frame(&app);
        assert!(after[1] < before[1] && after[2] == before[2], "it moves");
    }
}
