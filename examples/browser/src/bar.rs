//! The bar with the address, and how far the page has loaded.

use aratu::components::icon_button;
use aratu::web::Page;
use aratu::{
    Element, Icon, Insets, Keyboard, Weight, row, safe_area, show, signal, text, text_input,
};

use crate::look::{ACCENT, field_color, text_color};
use crate::{Browser, Way, request_of};

const BACK: Icon = Icon::new(include_str!("../icons/back.svg"));
const FORWARD: Icon = Icon::new(include_str!("../icons/forward.svg"));
const RELOAD: Icon = Icon::new(include_str!("../icons/reload.svg"));
const STOP: Icon = Icon::new(include_str!("../icons/stop.svg"));
const MORE: Icon = Icon::new(include_str!("../icons/more.svg"));

fn address_field(page: Page) -> Element {
    let address = text_input(signal(String::new()))
        .placeholder("Search the web by address")
        .keyboard(Keyboard::Url)
        .on_submit(move |address| page.load(request_of(address)))
        .font_size(16.0)
        .color(text_color())
        .grow(1.0);
    row()
        .flex(1.0)
        .height(40.0)
        .center()
        .padding_edges(Insets::horizontal(12.0))
        .radius(10.0)
        .background(field_color())
        .child(address)
}

pub(crate) fn toolbar(browser: Browser) -> Element {
    let page = browser.page;
    let back = icon_button(BACK, "Back", move || page.go_back());
    let forward = icon_button(FORWARD, "Forward", move || page.go_forward());
    let image = move || if page.is_loading() { STOP } else { RELOAD };
    let name = move || {
        if page.is_loading() {
            "Stop"
        } else {
            "Load again"
        }
    };
    let reload = icon_button(image, name, move || {
        if page.is_loading() {
            page.stop();
        } else {
            page.reload();
        }
    });
    let more = icon_button(MORE, "More", move || browser.open_sheet());
    let is_apart = move || browser.way.get() != Way::Usual;
    row()
        .center()
        .shrink(0.0)
        .padding_edges(|| {
            let covered = Insets {
                bottom: 0.0,
                ..safe_area()
            };
            covered + Insets::vertical(6.0) + Insets::horizontal(4.0)
        })
        .child(back.disabled(move || !page.can_go_back()))
        .child(forward.disabled(move || !page.can_go_forward()))
        .child(show(is_apart, || {
            text("Apart")
                .font_size(13.0)
                .weight(Weight::SEMIBOLD)
                .color(ACCENT)
                .margin_edges(Insets::horizontal(6.0))
        }))
        .child(address_field(page))
        .child(reload)
        .child(more)
}

pub(crate) fn progress_bar(page: Page) -> Element {
    let loaded = row()
        .width_fraction(move || page.progress().clamp(0.0, 1.0))
        .background(ACCENT)
        .opacity(move || if page.is_loading() { 1.0 } else { 0.0 });
    row()
        .height(2.0)
        .shrink(0.0)
        .background(field_color())
        .child(loaded)
}

pub(crate) fn notice(browser: Browser) -> Element {
    let told = move || match browser.page.http_error() {
        Some(number) if browser.notice.with(String::is_empty) => {
            format!("The server answered with error {number}")
        }
        _ => browser.notice.get(),
    };
    let line = move || {
        row()
            .shrink(0.0)
            .padding_edges(Insets::horizontal(16.0) + Insets::vertical(8.0))
            .background(field_color())
            .child(text(told).font_size(14.0).color(text_color()).max_lines(2))
    };
    show(move || !told().is_empty(), line)
}
