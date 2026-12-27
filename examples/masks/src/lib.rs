//! What is seen through masks: words full of color, a picture in the shape of an icon and with the
//! shadow of that shape, lines that wait for their words, and a list that fades out at its ends.

use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

use aratu::{
    Align, Config, Element, Error, Gradient, Icon, ImageSource, Insets, Rgba, Role, Shadow, Signal,
    Spring, column, icon, image, light_dark, list, one_of, repeat, row, safe_area, show, signal,
    spring, text, text_scale,
};
use support::{Arguments, script};

const SHAPES: [&str; 3] = [
    include_str!("../icons/drop.svg"),
    include_str!("../icons/star.svg"),
    include_str!("../icons/heart.svg"),
];
const LIFTED: Shadow = Shadow {
    color: Rgba::new(15, 23, 42, 110),
    blur: 24.0,
    offset: [0.0, 10.0],
    spread: 0.0,
};
const SCENE: &str = "<svg viewBox='0 0 160 160'>\
    <defs><linearGradient id='sky' x1='0' y1='0' x2='0' y2='1'>\
    <stop offset='0' stop-color='#1e3a5f'/><stop offset='1' stop-color='#f2a65a'/>\
    </linearGradient></defs>\
    <path d='M0 0H160V160H0z' fill='url(#sky)'/>\
    <circle cx='104' cy='66' r='18' fill='#ffe8b8'/>\
    <path d='M0 104Q40 78 84 102T160 92V160H0z' fill='#4f3f63'/>\
    <path d='M0 128Q52 108 96 126T160 118V160H0z' fill='#2a2745'/></svg>";
const COLORS: [Rgba; 3] = [
    Rgba::hex(0x0ea5a4),
    Rgba::hex(0xf97362),
    Rgba::hex(0x6d5bd0),
];
const POOL_WIDTH: f32 = 260.0;
const PICTURE_SIDE: f32 = 148.0;
const LINE_HEIGHT: f32 = 48.0;
const SCRIPT_INTERVAL: Duration = Duration::from_millis(900);

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    let is_scripted = options.auto;
    let config = Config {
        title: "Aratu: masks".into(),
        size: (420.0, 760.0),
        background: Rgba::hex(0xf8fafc),
        dark_background: Some(Rgba::hex(0x0b1220)),
        ..Config::default()
    };
    options.run(config, move || {
        let shape = Shape::new();
        if is_scripted {
            script::every(SCRIPT_INTERVAL, move |_| shape.show_next());
        }
        screen(shape)
    })
}

#[derive(Clone, Copy, PartialEq)]
struct Shape {
    shown: Signal<usize>,
    size: Signal<f32>,
}

impl Shape {
    fn new() -> Self {
        Self {
            shown: signal(0),
            size: signal(1.0),
        }
    }

    fn show_next(self) {
        self.shown
            .update(|shown| *shown = (*shown + 1) % SHAPES.len());
        self.size.set(0.3);
        spring(self.size, 1.0, Spring::new(2.4, 0.6));
    }
}

fn ink() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0x0f172a), Rgba::hex(0xe2e8f0))
}

fn waiting_ink() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0xdbe2ea), Rgba::hex(0x1e293b))
}

fn colorful(words: &str) -> Element {
    let shift = signal(0.0);
    let once = COLORS.len() as f32 * POOL_WIDTH;
    repeat(shift, once, 9.0);
    let colors = COLORS.into_iter().cycle().take(2 * COLORS.len() + 1);
    let pools = row()
        .size(2.0 * once, 60.0)
        .shrink(0.0)
        .gradient(Gradient::new(colors).angle(FRAC_PI_2))
        .offset(move || [-shift.get(), 0.0]);
    let words = text(words).font_size(44.0).bold();
    row()
        .height(56.0)
        .shrink(0.0)
        .background(COLORS[0])
        .child(pools)
        .mask(words)
        .accessibility_role(Role::Header)
        .accessibility_label("Through masks")
}

fn picture(shape: Shape) -> Element {
    let shown = move || SHAPES[shape.shown.get()];
    let through = icon(move || Icon::new(shown())).font_size(PICTURE_SIDE);
    let through = through.scale(shape.size);
    let lifted = image(move || ImageSource::Static(shown().as_bytes()))
        .fill()
        .tint(Rgba::hex(0x2a2745))
        .drop_shadow(LIFTED)
        .scale(shape.size);
    let scene = image(SCENE.as_bytes())
        .absolute()
        .inset(0.0)
        .mask(column().fill().center().child(through));
    column()
        .size(PICTURE_SIDE, PICTURE_SIDE)
        .child(lifted)
        .child(scene)
        .on_tap(move || shape.show_next())
        .accessibility_role(Role::Button)
        .accessibility_label("The next shape")
}

fn waiting() -> Element {
    let bar = |width: f32| {
        row()
            .width_fraction(width)
            .height(12.0)
            .radius(6.0)
            .background(Rgba::BLACK)
    };
    let widths = [0.7, 1.0, 0.9, 0.45];
    let shift = signal(-0.6);
    repeat(shift, 1.6, 1.5);
    let bright = Rgba::WHITE.with_opacity(0.7);
    let glow = Gradient::new([Rgba::TRANSPARENT, bright, Rgba::TRANSPARENT]);
    let glow = row().fill().gradient(glow.angle(FRAC_PI_2));
    column()
        .height(100.0)
        .background(waiting_ink())
        .child(glow.slide(move || [shift.get(), 0.0]))
        .mask(column().fill().gap(16.0).children(widths.map(bar)))
        .accessibility_label("Loading")
}

fn soft_ends() -> Element {
    let end = |colors: [Rgba; 2]| row().height(LINE_HEIGHT).gradient(Gradient::new(colors));
    let [none, whole] = [Rgba::TRANSPARENT, Rgba::BLACK];
    column()
        .fill()
        .child(end([none, whole]))
        .child(column().flex(1.0).background(whole))
        .child(end([whole, none]))
}

fn lines() -> Element {
    let line = |index: Signal<usize>| {
        let tag = row()
            .size(10.0, 10.0)
            .radius(5.0)
            .background(move || COLORS[index.get() % COLORS.len()]);
        let words = text(move || format!("Line {} of what goes by", index.get() + 1));
        row()
            .align(Align::Center)
            .gap(14.0)
            .padding_edges(Insets::horizontal(4.0))
            .child(tag)
            .child(words.font_size(16.0).color(ink()))
    };
    let lines = move |scale: f32| {
        list(1_000, LINE_HEIGHT * scale, line).content_insets(|| {
            Insets::vertical(LINE_HEIGHT / 2.0) + Insets::bottom(safe_area().bottom)
        })
    };
    one_of(text_scale, lines).flex(1.0).mask(soft_ends())
}

fn screen(shape: Shape) -> Element {
    let is_loading = signal(true);
    let told = || {
        let told = "The tide went out, and what had waited under it came to be seen.";
        text(told).font_size(16.0).color(ink())
    };
    let beside = column()
        .flex(1.0)
        .min_height(44.0)
        .on_tap(move || is_loading.update(|is_loading| *is_loading = !*is_loading))
        .child(show(is_loading, waiting))
        .child(show(move || !is_loading.get(), told));
    let top = row().gap(20.0).align(Align::Center);
    column()
        .fill()
        .gap(20.0)
        .padding_edges(|| Insets {
            bottom: 0.0,
            ..safe_area() + Insets::all(20.0)
        })
        .child(colorful("Through masks"))
        .child(top.child(picture(shape)).child(beside))
        .child(lines())
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

#[cfg(test)]
mod tests {
    use aratu::Headless;
    use aratu::explorer::{Explorer, Rule};

    use super::*;

    #[test]
    fn a_tap_on_the_picture_shows_it_through_the_next_shape() {
        let shape = signal(None);
        let mut app = Headless::new(420.0, 760.0, 1.0, move || {
            let new = Shape::new();
            shape.set(Some(new));
            screen(new)
        });
        let shape = shape.get().expect("it was made");
        for expected in [1, 2, 0] {
            app.tap("The next shape");
            app.advance(2.0);
            assert_eq!((shape.shown.get(), shape.size.get()), (expected, 1.0));
        }
    }

    #[test]
    fn what_the_lines_wait_for_comes_with_a_tap() {
        let mut app = Headless::new(420.0, 760.0, 1.0, || screen(Shape::new()));
        let is_told = |app: &Headless| app.read().iter().any(|words| words.contains("tide"));
        assert!(!is_told(&app));
        app.tap("Loading");
        app.advance(1.0);
        assert!(is_told(&app));
    }

    #[test]
    fn nothing_is_wrong_on_any_phone() {
        let explorer = Explorer::new(|| run(Arguments::from_script(None)));
        explorer
            .allow(Rule::LoadsForever, "masks/src/lib.rs")
            .explore();
    }
}
