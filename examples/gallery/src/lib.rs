//! A grid of pictures. The one that is tapped flies to a screen of its own, where it is zoomed, and
//! goes back with the finger that takes the screen away.

mod landscape;
#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::time::Duration;

use aratu::{
    Align, Config, Element, Error, Fit, Icon, ImageSource, Insets, Rgba, Role, Spring, Stack,
    column, icon, image, list, row, safe_area, stack, text,
};
use support::{Arguments, script};

const USAGE: &str = "\
  --count N        pictures in the grid (default 60)";

const BACK: Icon = Icon::new(include_str!("../icons/back.svg"));

const BACKGROUND: Rgba = Rgba::hex(0x101418);
const TEXT_COLOR: Rgba = Rgba::hex(0xe8eef2);
const MUTED_COLOR: Rgba = Rgba::hex(0x8a99a6);
const COLUMNS: usize = 3;
const GAP: f32 = 3.0;
const ROW_HEIGHT: f32 = 124.0;
const BAR_HEIGHT: f32 = 52.0;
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

fn bar(content: Element) -> Element {
    row()
        .height(BAR_HEIGHT)
        .shrink(0.0)
        .padding_edges(Insets {
            left: 16.0,
            right: 16.0,
            ..Insets::default()
        })
        .align(Align::Center)
        .child(content)
}

fn grid(nav: Stack<Screen>, pictures: Vec<ImageSource>) -> Element {
    let rows = pictures.len().div_ceil(COLUMNS);
    let pictures = Rc::new(pictures);
    let title = text("Gallery").font_size(24.0).bold().color(TEXT_COLOR);
    let rows = list(rows, ROW_HEIGHT, move |index| {
        let pictures = Rc::clone(&pictures);
        let cells = (0..COLUMNS).map(move |column| {
            let number = move || index.get() * COLUMNS + column;
            let pictures = Rc::clone(&pictures);
            let last = pictures.len() - 1;
            image(move || pictures[number().min(last)].clone())
                .fit(Fit::Cover)
                .flex(1.0)
                .radius(4.0)
                .hidden(move || number() > last)
                .accessibility_role(Role::Button)
                .accessibility_label("Picture")
                .accessibility_value(move || (number() + 1).to_string())
                .on_tap(move || nav.push(Screen::Picture(number())))
                .shared_element(number, picture_spring())
        });
        row().gap(GAP).children(cells)
    });
    column()
        .fill()
        .background(BACKGROUND)
        .padding_edges(|| Insets {
            bottom: 0.0,
            ..safe_area()
        })
        .child(bar(title))
        .child(rows.gap(GAP).padding(GAP).flex(1.0))
}

fn viewer(nav: Stack<Screen>, number: usize, picture: ImageSource) -> Element {
    let back = row()
        .size(32.0, 32.0)
        .center()
        .accessibility_label("Back")
        .on_tap(move || {
            nav.pop();
        })
        .child(icon(BACK).font_size(22.0).color(TEXT_COLOR));
    let title = text(format!("Picture {}", number + 1))
        .font_size(17.0)
        .bold()
        .color(TEXT_COLOR);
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
        .child(bar(row()
            .gap(8.0)
            .align(Align::Center)
            .child(back)
            .child(title)))
        .child(column().flex(1.0).child(picture).zoomable(MAX_ZOOM))
        .child(row().padding(16.0).center().child(hint))
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
