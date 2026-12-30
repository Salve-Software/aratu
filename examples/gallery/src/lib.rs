//! A grid of pictures. The one that is tapped flies to a screen of its own, where it is zoomed, and
//! goes back with the finger that takes the screen away.

mod landscape;
#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::time::Duration;

use aratu::{
    Align, Appearance, Config, Element, Error, Fit, GlassGroup, Icon, ImageSource, Insets,
    Material, Rgba, Role, Spring, Stack, column, icon, image, list, row, safe_area, set_appearance,
    stack, text,
};
use support::{Arguments, script};

const USAGE: &str = "\
  --count N        pictures in the grid (default 60)";

const BACK: Icon = Icon::new(include_str!("../icons/back.svg"));

const BACKGROUND: Rgba = Rgba::hex(0x101418);
const TEXT_COLOR: Rgba = Rgba::hex(0xe8eef2);
const MUTED_COLOR: Rgba = Rgba::hex(0x8a99a6);
// Where the system has no material to show behind the bars and buttons.
const BAR_COLOR: Rgba = Rgba::new(16, 20, 24, 235);
const COLUMNS: usize = 3;
const GAP: f32 = 3.0;
const ROW_HEIGHT: f32 = 124.0;
const BAR_HEIGHT: f32 = 52.0;
const BUTTON_SIDE: f32 = 44.0;
const GAP_OF_GLASS: f32 = 16.0;
const MAX_ZOOM: f32 = 5.0;
const SCRIPT_INTERVAL: Duration = Duration::from_millis(800);

#[derive(Clone, Copy)]
enum Screen {
    Grid,
    Picture(usize),
}

/// Runs the example with the options of a command line.
pub fn run(mut arguments: Arguments) -> Result<(), Error> {
    let count = arguments.option("--count").unwrap_or(60);
    let options = arguments.finish(USAGE);
    let is_scripted = options.auto;
    let config = Config {
        title: "Aratu: gallery".into(),
        size: (420.0, 760.0),
        background: BACKGROUND,
        ..Config::default()
    };
    set_appearance(Some(Appearance::Dark));
    options.run(config, move || {
        let nav = Stack::new(Screen::Grid);
        if is_scripted {
            script::every(SCRIPT_INTERVAL, move |step| {
                let shown = step / 2 * 5 % count.min(15);
                if step % 2 == 0 {
                    nav.push(Screen::Picture(shown));
                } else {
                    nav.pop();
                }
            });
        }
        app(nav, count)
    })
}

fn app(nav: Stack<Screen>, count: usize) -> Element {
    let pictures: Vec<ImageSource> = (0..count).map(landscape::draw).collect();
    stack(nav, move |screen| match screen {
        Screen::Grid => grid(nav, pictures.clone()),
        Screen::Picture(number) => viewer(nav, number, pictures[number].clone()),
    })
}

fn picture_spring() -> Spring {
    Spring::new(3.0, 1.0)
}

// A bar over what comes after it, which goes on under the bar and the system's.
fn bar() -> Element {
    row()
        .absolute()
        .left(0.0)
        .right(0.0)
        .top(0.0)
        .height(|| safe_area().top + BAR_HEIGHT)
        .padding_edges(|| Insets {
            top: safe_area().top,
            left: safe_area().left + 16.0,
            right: safe_area().right + 16.0,
            bottom: 0.0,
        })
        .align(Align::Center)
}

fn grid(nav: Stack<Screen>, pictures: Vec<ImageSource>) -> Element {
    let title = text("Gallery").font_size(24.0).bold().color(TEXT_COLOR);
    let (count, pictures) = (pictures.len(), Rc::new(pictures));
    let pictures = list(count, ROW_HEIGHT, move |number| {
        let pictures = Rc::clone(&pictures);
        image(move || pictures[number.get()].clone())
            .fit(Fit::Cover)
            .radius(4.0)
            .accessibility_role(Role::Button)
            .accessibility_label("Picture")
            .accessibility_value(move || (number.get() + 1).to_string())
            .on_tap(move || nav.push(Screen::Picture(number.get())))
            .shared_element(move || number.get(), picture_spring())
    });
    let under_bars = || Insets {
        top: safe_area().top + BAR_HEIGHT,
        bottom: safe_area().bottom,
        ..Insets::default()
    };
    let header = bar().background(BAR_COLOR).material(Material::BAR);
    column()
        .fill()
        .background(BACKGROUND)
        .padding_edges(|| Insets {
            top: 0.0,
            bottom: 0.0,
            ..safe_area()
        })
        .child(header.child(title))
        .child(
            pictures
                .columns(COLUMNS)
                .gap(GAP)
                .padding(GAP)
                .flex(1.0)
                .content_insets(under_bars),
        )
}

fn viewer(nav: Stack<Screen>, number: usize, picture: ImageSource) -> Element {
    let glass = Material::GLASS.group(GlassGroup::new(GAP_OF_GLASS));
    let back = row()
        .size(BUTTON_SIDE, BUTTON_SIDE)
        .radius(BUTTON_SIDE / 2.0)
        .center()
        .background(BAR_COLOR)
        .material(glass.interactive())
        .accessibility_label("Back")
        .on_tap(move || {
            nav.pop();
        })
        .child(icon(BACK).font_size(22.0).color(TEXT_COLOR));
    let title = text(format!("Picture {}", number + 1))
        .font_size(17.0)
        .bold()
        .color(TEXT_COLOR);
    let title = row()
        .height(BUTTON_SIDE)
        .padding_edges(Insets::horizontal(16.0))
        .radius(BUTTON_SIDE / 2.0)
        .center()
        .background(BAR_COLOR)
        .material(glass)
        .child(title);
    let hint = text("Pinch, tap twice, or swipe back")
        .font_size(13.0)
        .color(MUTED_COLOR);
    let picture = image(picture)
        .fit(Fit::Contain)
        .flex(1.0)
        .accessibility_label("The picture")
        .shared_element(move || number, picture_spring());
    column()
        .fill()
        .background(BACKGROUND)
        .padding_edges(safe_area)
        .child(bar().gap(12.0).child(back).child(title))
        .child(column().flex(1.0).child(picture).zoomable(MAX_ZOOM))
        .child(row().padding(16.0).center().child(hint))
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
