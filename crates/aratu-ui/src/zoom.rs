//! An element that two fingers enlarge and one moves about, as a photo.

use aratu_reactive::{Signal, batch, signal};

use crate::host::gestures::aims::Tapped;
use crate::host::gestures::pans::{Pan, PanAxis, PanPhase};
use crate::host::pinches::Pinch;
use crate::{Element, Spring, spring, spring_from, stop_animation};

/// How many times as large two taps make an element, if it may be that large.
const TWO_TAPS: f32 = 2.5;
/// The part of a pull that shows past the edge, and the power of what is too large or too small.
const GIVE: f32 = 0.55;
const RESISTS: f32 = 0.35;
/// How far on something let go of moves, in seconds at the speed it had.
const THROWN: f32 = 0.2;
/// How near its edge, in points, an enlarged element is at it, and leaves a finger to what is around.
const EDGE: f32 = 0.5;

fn motion() -> Spring {
    Spring::new(2.5, 1.0)
}

/// How far an element's middle is from its place, and how many times as large it is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    offset: [f32; 2],
    size: f32,
}

impl Pose {
    const AT_REST: Self = Self {
        offset: [0.0, 0.0],
        size: 1.0,
    };

    /// As large as `size`, with what is at a point `about` its place still there.
    fn enlarged(self, about: [f32; 2], size: f32) -> Self {
        let by = size / self.size;
        let keep = |axis: usize| about[axis] - (about[axis] - self.offset[axis]) * by;
        Self {
            offset: [keep(0), keep(1)],
            size,
        }
    }

    fn moved(self, by: [f32; 2]) -> Self {
        let offset = [0, 1].map(|axis| self.offset[axis] + by[axis]);
        Self { offset, ..self }
    }

    /// How far it goes each way before there is a gap at the edge of its place.
    fn room(self, place: [f32; 2]) -> [f32; 2] {
        place.map(|side| (side * (self.size - 1.0) / 2.0).max(0.0))
    }

    /// Whether it has room to go the way of `travel`, along the way that is most of it.
    fn goes(self, travel: [f32; 2], place: [f32; 2]) -> bool {
        let axis = usize::from(travel[1].abs() > travel[0].abs());
        let room = self.room(place)[axis];
        match travel[axis] > 0.0 {
            true => self.offset[axis] < room - EDGE,
            false => self.offset[axis] > -room + EDGE,
        }
    }

    fn within(self, place: [f32; 2]) -> Self {
        let room = self.room(place);
        let offset = [0, 1].map(|axis| self.offset[axis].clamp(-room[axis], room[axis]));
        Self { offset, ..self }
    }

    /// Gives less and less past the edges, and never as much as the place.
    fn pulled(self, place: [f32; 2]) -> Self {
        let inside = self.within(place);
        let offset = [0, 1].map(|axis| {
            let past = self.offset[axis] - inside.offset[axis];
            let shows = 1.0 - 1.0 / (past.abs() * GIVE / place[axis].max(1.0) + 1.0);
            inside.offset[axis] + (shows * place[axis]).copysign(past)
        });
        Self { offset, ..self }
    }
}

fn resisted(size: f32, most: f32) -> f32 {
    let fits = size.clamp(1.0, most);
    fits * (size / fits).powf(RESISTS)
}

#[derive(Clone, Copy)]
struct Zoom {
    offset: [Signal<f32>; 2],
    size: Signal<f32>,
    held: Signal<Option<Pose>>,
    place: Signal<[f32; 2]>,
    most: f32,
}

impl Zoom {
    fn pose(self) -> Pose {
        Pose {
            offset: self.offset.map(Signal::get_untracked),
            size: self.size.get_untracked(),
        }
    }

    /// Where it was as the fingers that have it took it, which stops it there.
    fn hold(self) -> Pose {
        if let Some(pose) = self.held.get_untracked() {
            return pose;
        }
        for moving in [self.offset[0], self.offset[1], self.size] {
            stop_animation(moving);
        }
        let pose = self.pose();
        self.held.set(Some(pose));
        pose
    }

    fn show(self, pose: Pose) {
        batch(|| {
            self.offset[0].set(pose.offset[0]);
            self.offset[1].set(pose.offset[1]);
            self.size.set(pose.size);
        });
    }

    /// Lets go of it, to come to rest where it leaves no gap.
    fn let_go(self, pose: Pose, speed: [f32; 2], place: [f32; 2]) {
        self.held.set(None);
        let thrown = speed.map(|speed| speed * THROWN);
        let rest = pose.moved(thrown).within(place);
        for axis in [0, 1] {
            let to = rest.offset[axis];
            spring_from(self.offset[axis], to, speed[axis], motion());
        }
        spring(self.size, rest.size, motion());
    }

    /// Whether a finger that went so far moves it: enlarged, with room to go that way.
    fn takes(self, travel: [f32; 2]) -> bool {
        let pose = self.pose();
        pose.size > 1.01 && pose.goes(travel, self.place.get_untracked())
    }

    fn pinched(self, pinch: Pinch) {
        self.place.set(pinch.size);
        let from = self.hold();
        let size = resisted(from.size * pinch.scale, self.most);
        let now = from.enlarged(pinch.about, size).moved(pinch.by);
        match pinch.phase {
            PanPhase::Moved => self.show(now),
            PanPhase::Released => {
                let middle = [0, 1].map(|axis| pinch.about[axis] + pinch.by[axis]);
                let rest = now.enlarged(middle, size.clamp(1.0, self.most));
                self.let_go(rest, pinch.speed, pinch.size);
            }
            PanPhase::Cancelled => self.let_go(from, [0.0, 0.0], pinch.size),
        }
    }

    fn panned(self, pan: Pan) {
        self.place.set(pan.size);
        let from = self.hold();
        let now = from.moved(pan.by);
        match pan.phase {
            PanPhase::Moved => self.show(now.pulled(pan.size)),
            PanPhase::Released => self.let_go(now, pan.speed, pan.size),
            PanPhase::Cancelled => self.let_go(from, [0.0, 0.0], pan.size),
        }
    }

    fn tapped_twice(self, tap: Tapped) {
        self.place.set(tap.size);
        let now = self.pose();
        let to = match now.size > 1.01 {
            true => Pose::AT_REST,
            false => now.enlarged(tap.about, TWO_TAPS.min(self.most)),
        };
        self.let_go(to, [0.0, 0.0], tap.size);
    }
}

impl Element {
    /// Two fingers or two taps enlarge the element up to `most` times, and one then moves it.
    pub fn zoomable(self, most: f32) -> Self {
        let zoom = Zoom {
            offset: [signal(0.0), signal(0.0)],
            size: signal(1.0),
            held: signal(None),
            place: signal([0.0, 0.0]),
            most: most.max(1.0),
        };
        self.offset(move || zoom.offset.map(Signal::get))
            .scale(move || zoom.size.get())
            .on_pinch(move |pinch| zoom.pinched(pinch))
            .on_double_tap(move |tap| zoom.tapped_twice(tap))
            .on_pan_while(
                PanAxis::Any,
                move |travel| zoom.takes(travel),
                move |pan| zoom.panned(pan),
            )
    }
}

#[cfg(test)]
mod tests {
    use crate::{Element, Headless, Rgba, column, row, scroll};

    const INK: Rgba = Rgba::rgb(10, 20, 30);

    /// An element of 200 by 100.
    fn photo() -> Element {
        let photo = row().size(200.0, 100.0).shrink(0.0).background(INK);
        photo.zoomable(4.0)
    }

    /// The same in the middle of a view of 400 by 400.
    fn viewer() -> Headless {
        Headless::new(400.0, 400.0, 1.0, || {
            column().fill().center().child(photo())
        })
    }

    /// Where the photo is in the window, also past its edges.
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
