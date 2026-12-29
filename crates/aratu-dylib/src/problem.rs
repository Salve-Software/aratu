//! What keeps the new version from running, over the one that runs.

use aratu_ui::{
    Align, Element, FontFamily, Insets, Rgba, Signal, column, horizontal_scroll, overlay, row,
    scroll, show_tool, signal, text, unowned, window_safe_area, window_size,
};

const MAX_HEIGHT: f32 = 0.6;
const MAX_LENGTH: usize = 8_000;
const PANEL: Rgba = Rgba::hex(0x1f1416);
const TITLE: Rgba = Rgba::hex(0xfca5a5);
const MESSAGE: Rgba = Rgba::hex(0xf3e8e9);
const BUTTON: Rgba = Rgba::hex(0x43292d);

thread_local! {
    static PROBLEM: Signal<String> = unowned(|| signal(String::new()));
}

pub(crate) fn show(mut problem: String) {
    let end = problem.floor_char_boundary(MAX_LENGTH);
    problem.truncate(end);
    show_tool(!problem.is_empty());
    PROBLEM.with(|shown| shown.set(problem));
}

pub(crate) fn hide() {
    show(String::new());
}

pub(crate) fn panel() -> Element {
    let problem = PROBLEM.with(|problem| *problem);
    overlay(
        move || problem.with(|problem| !problem.is_empty()),
        move || {
            let close = row()
                .padding_edges(Insets::horizontal(14.0) + Insets::vertical(8.0))
                .radius(8.0)
                .background(BUTTON)
                .on_tap(hide)
                .child(text("Hide").font_size(14.0).bold().color(MESSAGE));
            let title = text("The new version does not build")
                .font_size(16.0)
                .bold()
                .color(TITLE);
            let message = text(move || problem.get())
                .font(&FontFamily::MONOSPACED)
                .font_size(12.0)
                .color(MESSAGE);
            let panel = column()
                .shrink(0.0)
                .max_height(|| window_size()[1] * MAX_HEIGHT)
                .gap(12.0)
                .background(PANEL)
                .padding_edges(|| {
                    Insets {
                        top: 0.0,
                        ..window_safe_area()
                    } + Insets::all(16.0)
                })
                .child(
                    row()
                        .shrink(0.0)
                        .align(Align::Center)
                        .child(title.flex(1.0))
                        .child(close),
                )
                .child(scroll().child(horizontal_scroll().shrink(0.0).child(message)));
            column().fill().child(row().flex(1.0)).child(panel)
        },
    )
}

#[cfg(test)]
mod tests {
    use aratu_ui::Headless;

    use super::*;

    #[test]
    fn the_errors_of_a_build_are_over_the_app_until_they_are_hidden_or_corrected() {
        let app = || column().fill().child(text("The app")).child(panel());
        let mut app = Headless::new(390.0, 844.0, 1.0, app);
        let errors = format!("error: expected `;`\n{}", "é".repeat(MAX_LENGTH));
        for correct in [false, true] {
            show(errors.clone());
            app.settle();
            assert!(
                app.read()
                    .iter()
                    .any(|text| text.starts_with("error: expected"))
            );
            assert!(app.find("The app").is_some(), "it still runs behind");
            if correct {
                hide();
            } else {
                app.tap("Hide");
            }
            app.settle();
            assert!(app.find("Hide").is_none());
        }
    }
}
