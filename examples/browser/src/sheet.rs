//! The sheet with what the page is about.

use aratu::{
    Corners, Element, Insets, Rgba, Shadow, Spring, Transition, column, light_dark, row, safe_area,
    text,
};

use crate::look::{filled_button, muted_color, quiet_button, text_color};
use crate::{Browser, HOME, Way};

fn way_button(browser: Browser) -> Element {
    let Browser { page, way, .. } = browser;
    if way.get_untracked() == Way::Usual {
        let open_apart = move || way.set(Way::Apart(page.url()));
        quiet_button("Open apart", open_apart).disabled(move || page.url().starts_with(HOME))
    } else {
        quiet_button("Back to the usual page", move || way.set(Way::Usual))
    }
}

fn sheet(browser: Browser) -> Element {
    let title = text(move || {
        let title = browser.page.title();
        if title.is_empty() {
            "Untitled page".to_owned()
        } else {
            title
        }
    });
    let word_count = text(move || match browser.word_count.get() {
        Some(count) => format!("{count} words"),
        None => "Counting its words".to_owned(),
    });
    let done = filled_button("Done", move || browser.has_sheet.set(false));
    column()
        .absolute()
        .left(0.0)
        .right(0.0)
        .bottom(0.0)
        .gap(8.0)
        .padding_edges(|| {
            let covered = Insets {
                top: 0.0,
                ..safe_area()
            };
            covered + Insets::all(20.0)
        })
        .radius(22.0)
        .corners(Corners::TOP)
        .background(light_dark(Rgba::WHITE, Rgba::hex(0x1e293b)))
        .shadow(Shadow {
            color: Rgba::new(15, 23, 42, 60),
            blur: 24.0,
            offset: [0.0, -4.0],
            spread: 0.0,
        })
        .transition(
            Transition::still()
                .slide([0.0, 1.0])
                .spring(Spring::new(3.0, 1.0)),
        )
        .child(title.font_size(22.0).bold().color(text_color()))
        .child(word_count.font_size(15.0).color(muted_color()))
        .child(row().height(8.0))
        .child(way_button(browser))
        .child(done)
}

pub(crate) fn sheet_over_scrim(browser: Browser) -> Element {
    let scrim = row()
        .absolute()
        .inset(0.0)
        .background(Rgba::new(15, 23, 42, 110))
        .on_tap(move || browser.has_sheet.set(false))
        .transition(Transition::fade());
    column()
        .absolute()
        .inset(0.0)
        .child(scrim)
        .child(sheet(browser))
}
