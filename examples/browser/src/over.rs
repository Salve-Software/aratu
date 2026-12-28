//! The page, and what is over it: the way to its top, and why it did not load.

use aratu::web::Page;
use aratu::{
    Element, Icon, Justify, Rgba, TextAlign, Transition, column, icon, light_dark, row, safe_area,
    show, text,
};

use crate::look::{ACCENT, DARK_BACKGROUND, filled_button, muted_color, text_color};

const UP: Icon = Icon::new(include_str!("../icons/up.svg"));
const GO_UP: &str = "scrollTo({ top: 0, behavior: 'smooth' })";
const FAR_DOWN: f32 = 400.0;

fn failure(page: Page) -> Element {
    let why = move || {
        let error = page.load_error();
        error.map_or_else(String::new, |error| error.message)
    };
    let load_again = move || {
        if let Some(error) = page.load_error() {
            page.load(error.url);
        }
    };
    let title = text("This page did not load").font_size(22.0).bold();
    let why = text(why).font_size(15.0).text_align(TextAlign::Center);
    column()
        .fill()
        .center()
        .justify(Justify::Center)
        .gap(8.0)
        .padding(32.0)
        .background(light_dark(Rgba::WHITE, DARK_BACKGROUND))
        .child(title.color(text_color()))
        .child(why.color(muted_color()))
        .child(row().height(8.0))
        .child(filled_button("Try again", load_again))
}

fn way_up(page: Page) -> Element {
    row()
        .size(44.0, 44.0)
        .center()
        .justify(Justify::Center)
        .radius(22.0)
        .background(ACCENT)
        .on_tap(move || drop(page.evaluate(GO_UP)))
        .accessibility_label("Scroll to the top")
        .transition(Transition::fade().scale(0.8))
        .child(icon(|| UP).font_size(22.0).color(Rgba::WHITE))
}

pub(crate) fn page_with_what_is_over_it(page: Page) -> Element {
    let is_far_down = move || page.scroll_offset()[1] > FAR_DOWN;
    let way_up = show(is_far_down, move || way_up(page))
        .absolute()
        .right(16.0)
        .bottom(move || safe_area().bottom + 16.0);
    let has_failed = move || page.load_error().is_some();
    let failure = show(has_failed, move || failure(page))
        .absolute()
        .inset(0.0);
    column()
        .flex(1.0)
        .child(page.element().flex(1.0))
        .child(way_up)
        .child(failure)
}
