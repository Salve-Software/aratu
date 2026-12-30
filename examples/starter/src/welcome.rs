//! The first screen of a new app: a claw that snaps at 120 Hz, and how much of a frame that takes.

mod movement;

use std::f32::consts::PI;
use std::time::Duration;

use aratu::prelude::*;

use movement::{BLADES, LENGTH};

const INK: Rgba = Rgba::hex(0x1c070f);
const CREAM: Rgba = Rgba::hex(0xfff3e4);
const WINE: Rgba = Rgba::hex(0x3a0810);
const GROUND: [u32; 3] = [0xffe07a, 0xffbd3a, 0xff8a1f];
const DARK_GROUND: [u32; 3] = [0x26040d, 0x560d12, 0xa81e13];
const GROUND_ANGLE: f32 = 170.0 / 180.0 * PI;

const SIDE: f32 = 26.0;
const LARGEST_WIDTH: f32 = 460.0;
const ROOM_FOR_TEXTS: f32 = 344.0;
const NARROWEST_CLAW: f32 = 160.0;

// The drawings have units of their own: left, top, width and height. Those of the finger begin at the hinge.
const CLAW: [f32; 2] = [1010.0, 1114.0];
const PALM: [f32; 4] = [114.0, 381.0, 874.0, 727.0];
const HINGE: [f32; 2] = [326.5, 668.2];
const FINGER: [f32; 4] = [-118.5, -444.2, 674.0, 603.0];

const PALM_ART: Art = [
    include_bytes!("welcome/palm.svg"),
    include_bytes!("welcome/palm_dark.svg"),
];
const FINGER_ART: Art = [
    include_bytes!("welcome/finger.svg"),
    include_bytes!("welcome/finger_dark.svg"),
];
const BLADE_ART: Art = [
    include_bytes!("welcome/blade.svg"),
    include_bytes!("welcome/blade_dark.svg"),
];

const FIRST_SNAP: Duration = Duration::from_millis(500);
const HIGHEST_RATE: f64 = 120.0;
const REFRESH: Duration = Duration::from_nanos(1_000_000_000 / 120);

type Art = [&'static [u8]; 2];

#[derive(Clone, Copy)]
struct Claw {
    time: Signal<f32>,
    work: Signal<Option<Duration>>,
}

impl Claw {
    fn new() -> Self {
        Self {
            time: signal(LENGTH),
            work: signal(None),
        }
    }

    fn snap(self) {
        self.time.set(0.0);
        animate(self.time, LENGTH, (LENGTH, Curve::LINEAR)).essential();
    }

    fn tell_mean_work_after_each_snap(self) {
        let sum = signal((0, Duration::ZERO));
        effect(move || {
            let is_over = self.time.get() >= LENGTH;
            let (frames, time) = sum.get_untracked();
            if let Some(last) = last_frame_time() {
                sum.set_untracked((frames + 1, time + last));
            }
            if is_over && frames > 0 {
                self.work.set(Some(time / frames));
                sum.set_untracked((0, Duration::ZERO));
            }
        });
    }
}

// Yours takes its place in `lib.rs`. This file and its folder can go then.
pub(crate) fn screen(name: &'static str) -> Element {
    let claw = Claw::new();
    claw.tell_mean_work_after_each_snap();
    if !prefers_reduced_motion() {
        after(FIRST_SNAP, move || claw.snap());
    }
    let snaps = persisted("snaps", 0);
    let snap = move || {
        snaps.update(|snaps| *snaps += 1);
        claw.snap();
    };
    let drawing = drawing(claw.time).on_tap(snap).accessibility_hidden();
    let content = column()
        .width_fraction(1.0)
        .max_width(LARGEST_WIDTH)
        .gap(16.0)
        .padding_edges(|| safe_area() + Insets::horizontal(SIDE) + Insets::vertical(12.0))
        .min_height(|| window_size()[1])
        .child(top(name, snaps))
        .child(row().flex(1.0).center().child(drawing))
        .child(measures(claw))
        .child(snap_button().on_tap(snap));
    scroll()
        .gradient(ground)
        .align(Align::Center)
        .child(content)
}

fn ink() -> Rgba {
    light_dark(INK, CREAM)()
}

fn soft_ink() -> Rgba {
    ink().with_opacity(0.75)
}

fn ground() -> Gradient {
    let colors = match appearance() {
        Appearance::Light => GROUND,
        Appearance::Dark => DARK_GROUND,
    };
    Gradient::new(colors.map(Rgba::hex)).angle(GROUND_ANGLE)
}

fn top(name: &'static str, snaps: Signal<u32>) -> Element {
    let count = move || match snaps.get() {
        1 => "1 snap".to_owned(),
        snaps => format!("{snaps} snaps"),
    };
    let first_line = row()
        .align(Align::Baseline)
        .justify(Justify::SpaceBetween)
        .child(text(name).font_size(24.0).bold().color(ink))
        .child(text(count).font_size(15.0).color(soft_ink));
    let begin = text("It begins in src/lib.rs");
    column()
        .gap(2.0)
        .child(first_line)
        .child(begin.font_size(15.0).color(soft_ink))
}

fn snap_button() -> Element {
    let label = text("Snap").font_size(17.0).weight(Weight::SEMIBOLD);
    row()
        .center()
        .min_height(54.0)
        .radius(17.0)
        .background(ink)
        .fade_on_press()
        .child(label.color(light_dark(CREAM, WINE)))
}

fn measures(claw: Claw) -> Element {
    let work = claw.work;
    let rate = move || {
        let rate = work.get().map(|work| 1.0 / work.as_secs_f64());
        number(rate.map_or(HIGHEST_RATE, |rate| rate.min(HIGHEST_RATE)), 0)
    };
    let rate = text(rate)
        .font_size(118.0)
        .line_height(92.0)
        .weight(Weight::BLACK)
        .letter_spacing(-6.0)
        .color(ink)
        .max_text_scale(1.0);
    let unit = text("fps").font_size(26.0).bold().color(ink);
    let line = row()
        .align(Align::Baseline)
        .align_self(Align::Start)
        .gap(10.0)
        .scale(move || 1.0 + movement::kick(claw.time.get()))
        .child(rate)
        .child(unit.max_text_scale(1.0));
    let words = rich(move || words_of(work.get()));
    column()
        .gap(12.0)
        .child(line)
        .child(bar(work))
        .child(words.font_size(17.0).color(ink))
}

fn bar(work: Signal<Option<Duration>>) -> Element {
    let part = move || work.get().unwrap_or_default().div_duration_f32(REFRESH);
    let used = row()
        .width_fraction(move || part().min(1.0))
        .min_width(8.0)
        .radius(4.0)
        .background(ink);
    row()
        .height(8.0)
        .radius(4.0)
        .background(|| ink().with_opacity(0.18))
        .accessibility_hidden()
        .child(used)
}

fn words_of(work: Option<Duration>) -> Vec<Span> {
    let Some(work) = work else {
        return vec![span("Snap it to see how much of a frame it takes.")];
    };
    let millis = |time: Duration, decimals| number(time.as_secs_f64() * 1_000.0, decimals);
    let frame = format!(" of work in the {} ms of a frame.", millis(REFRESH, 1));
    let rest = if work < REFRESH {
        "\nThe rest is yours."
    } else {
        ""
    };
    vec![
        span(format!("{} ms", millis(work, 1))).bold(),
        span(frame),
        span(rest),
    ]
}

fn width_of_the_claw() -> f32 {
    let ([width, height], bars) = (window_size(), safe_area());
    let room = height - bars.top - bars.bottom - ROOM_FOR_TEXTS;
    let widest = width.min(LARGEST_WIDTH) - 2.0 * SIDE;
    (room * CLAW[0] / CLAW[1]).min(widest).max(NARROWEST_CLAW)
}

fn drawing(time: Signal<f32>) -> Element {
    let unit = memo(|| width_of_the_claw() / CLAW[0]);
    let hinged = move |piece: Element| {
        row()
            .absolute()
            .left(move || HINGE[0] * unit.get())
            .top(move || HINGE[1] * unit.get())
            .child(piece)
    };
    let blade = move |number| {
        hinged(piece(FINGER, BLADE_ART, unit))
            .rotation(-movement::blade_angle(number))
            .opacity(move || movement::blade_opacity(number, time.get()))
    };
    let finger = hinged(piece(FINGER, FINGER_ART, unit));
    row()
        .width(move || CLAW[0] * unit.get())
        .height(move || CLAW[1] * unit.get())
        .scale(move || 1.0 + movement::kick(time.get()))
        .rotation(move || movement::kick(time.get()))
        .children((1..=BLADES).rev().map(blade))
        .child(finger.rotation(move || -movement::finger(time.get())))
        .child(piece(PALM, PALM_ART, unit))
}

fn piece([left, top, width, height]: [f32; 4], [light, dark]: Art, unit: Memo<f32>) -> Element {
    let source = move || match appearance() {
        Appearance::Light => ImageSource::Static(light),
        Appearance::Dark => ImageSource::Static(dark),
    };
    image(source)
        .absolute()
        .left(move || left * unit.get())
        .top(move || top * unit.get())
        .width(move || width * unit.get())
        .height(move || height * unit.get())
}
