//! The page, and what is over it: the ways to its top and to its end, and why it did not load.

use aratu::web::Page;
use aratu::{
    Element, Icon, Justify, Rgba, TextAlign, Transition, column, icon, light_dark, row, safe_area,
    show, text,
};

use crate::look::{ACCENT, DARK_BACKGROUND, filled_button, muted_color, text_color};

const UP: Icon = Icon::new(include_str!("../icons/up.svg"));
const DOWN: Icon = Icon::new(include_str!("../icons/down.svg"));
const GO_UP: &str = "scrollTo({ top: 0, behavior: 'smooth' })";
const GO_DOWN: &str = "scrollTo({ top: document.body.scrollHeight, behavior: 'smooth' })";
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

fn way(page: Page, label: &'static str, sign: Icon, script: &'static str) -> Element {
    row()
        .size(44.0, 44.0)
        .center()
        .justify(Justify::Center)
        .radius(22.0)
        .background(ACCENT)
        .on_tap(move || drop(page.evaluate(script)))
        .accessibility_label(label)
        .transition(Transition::fade().scale(0.8))
        .child(icon(move || sign).font_size(22.0).color(Rgba::WHITE))
}

pub(crate) fn page_with_what_is_over_it(page: Page) -> Element {
    let is_far_down = move || page.scroll_offset()[1] > FAR_DOWN;
    let way_up = show(is_far_down, move || {
        way(page, "Scroll to the top", UP, GO_UP)
    });
    let has_more = move || page.has_loaded() && !page.has_reached_end();
    let way_down = show(has_more, move || {
        way(page, "Scroll to the end", DOWN, GO_DOWN)
    });
    let ways = row()
        .absolute()
        .right(16.0)
        .bottom(move || safe_area().bottom + 16.0)
        .gap(12.0)
        .children([way_up, way_down]);
    let has_failed = move || page.load_error().is_some();
    let failure = show(has_failed, move || failure(page))
        .absolute()
        .inset(0.0);
    column()
        .flex(1.0)
        .child(page.element().flex(1.0))
        .child(ways)
        .child(failure)
}
