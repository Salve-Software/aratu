//! Shows what the element under a tap is, and where the code makes it.

use aratu_dev::FromApp;
use aratu_ui::{
    Align, Element, FontFamily, Insets, Inspected, Justify, Rgba, Signal, column, inspect, memo,
    overlay, row, show, show_tool, signal, text, unowned, window_safe_area, window_size,
};

use crate::tool::tell;

const CONTENT: Rgba = Rgba::hex(0x2563eb);
const PADDING: Rgba = Rgba::hex(0x22c55e);
const SHADE_OPACITY: f32 = 0.3;
const CARD: Rgba = Rgba::hex(0x0f172a);
const BUTTON: Rgba = Rgba::hex(0x33415c);
const TITLE: Rgba = Rgba::hex(0xf8fafc);
const DETAIL: Rgba = Rgba::hex(0xb6c2d4);
const PLACE: Rgba = Rgba::hex(0x7dd3fc);
const MAX_TEXT: usize = 40;

#[derive(Clone, Copy)]
struct Inspector {
    is_on: Signal<bool>,
    path: Signal<Vec<Inspected>>,
    depth: Signal<usize>,
}

thread_local! {
    static INSPECTOR: Inspector = unowned(|| Inspector {
        is_on: signal(false),
        path: signal(Vec::new()),
        depth: signal(0),
    });
}

fn inspector() -> Inspector {
    INSPECTOR.with(|inspector| *inspector)
}

pub(crate) fn toggle() {
    let Inspector { is_on, path, .. } = inspector();
    path.set(Vec::new());
    is_on.set(!is_on.get_untracked());
    show_tool(is_on.get_untracked());
}

impl Inspector {
    fn select(self, [x, y]: [f32; 2]) {
        let path = inspect(x, y);
        let depth = path.len().saturating_sub(1);
        self.path.set(path);
        self.choose(depth);
    }

    fn choose(self, depth: usize) {
        self.depth.set(depth);
        if let Some(element) = self.selected() {
            let place = place_of(&element);
            let title = title_of(&element);
            tell(FromApp::Selected(format!("{place}  {title}")));
        }
    }

    fn selected(self) -> Option<Inspected> {
        self.path.with(|path| path.get(self.depth.get()).cloned())
    }
}

fn title_of(element: &Inspected) -> String {
    if element.text.is_empty() {
        return element.kind.to_owned();
    }
    let short: String = element.text.chars().take(MAX_TEXT).collect();
    let rest = if short.len() < element.text.len() {
        "…"
    } else {
        ""
    };
    format!("{} \"{short}{rest}\"", element.kind)
}

fn place_of(element: &Inspected) -> String {
    let place = element
        .source
        .map(|source| format!("{}:{}", source.file(), source.line()));
    place.unwrap_or_else(|| "made by the framework".into())
}

fn details_of(element: &Inspected) -> String {
    let Inspected {
        frame,
        padding: [left, top, right, bottom],
        gap,
        font_size,
        ..
    } = element;
    let mut details = vec![format!(
        "{} × {} at {}, {}",
        rounded(frame.w),
        rounded(frame.h),
        rounded(frame.x),
        rounded(frame.y)
    )];
    if element.padding != [0.0; 4] {
        details.push(format!("padding {top} {right} {bottom} {left}"));
    }
    if *gap != 0.0 {
        details.push(format!("gap {gap}"));
    }
    details.extend(font_size.map(|size| format!("font {size}")));
    details.join("  ·  ")
}

fn rounded(points: f32) -> f32 {
    (points * 10.0).round() / 10.0
}

pub(crate) fn layer() -> Element {
    let Inspector { is_on, .. } = inspector();
    overlay(move || is_on.get(), screen).as_tool()
}

fn screen() -> Element {
    let inspector = inspector();
    let has_selection = memo(move || inspector.selected().is_some());
    let is_low = memo(move || {
        let selected = inspector.selected();
        selected
            .is_some_and(|element| element.frame.y + element.frame.h / 2.0 > window_size()[1] / 2.0)
    });
    let taps = row().absolute().inset(0.0).on_tap_at(move |tap| {
        inspector.select([
            tap.about[0] + tap.size[0] / 2.0,
            tap.about[1] + tap.size[1] / 2.0,
        ]);
    });
    let side = |justify, is_here: Box<dyn Fn() -> bool>| {
        column()
            .absolute()
            .inset(0.0)
            .justify(justify)
            .padding_edges(|| window_safe_area() + Insets::all(12.0))
            .child(show(is_here, card))
    };
    column()
        .fill()
        .child(taps)
        .child(show(move || has_selection.get(), outline).absolute())
        .child(side(Justify::Start, Box::new(move || is_low.get())))
        .child(side(Justify::End, Box::new(move || !is_low.get())))
}

fn outline() -> Element {
    let frame = || {
        inspector()
            .selected()
            .map(|element| element.frame)
            .unwrap_or_default()
    };
    let padding = || {
        inspector()
            .selected()
            .map_or([0.0; 4], |element| element.padding)
    };
    let content = column()
        .flex(1.0)
        .background(CONTENT.with_opacity(SHADE_OPACITY));
    row()
        .absolute()
        .left(move || frame().x)
        .top(move || frame().y)
        .width(move || frame().w)
        .height(move || frame().h)
        .background(PADDING.with_opacity(SHADE_OPACITY))
        .border(1.0, CONTENT)
        .padding_edges(move || {
            let [left, top, right, bottom] = padding();
            Insets {
                top,
                left,
                bottom,
                right,
            }
        })
        .child(content)
}

fn card() -> Element {
    let inspector = inspector();
    let line = |of: fn(&Inspected) -> String, none: &'static str| {
        text(move || {
            inspector
                .selected()
                .map_or_else(|| none.to_owned(), |element| of(&element))
        })
    };
    let depth = inspector.depth;
    let last = move || inspector.path.with(Vec::len).saturating_sub(1);
    let outer = move || inspector.choose(depth.get().saturating_sub(1));
    let inner = move || inspector.choose((depth.get() + 1).min(last()));
    let buttons = row()
        .gap(8.0)
        .child(action("Outer", outer))
        .child(action("Inner", inner))
        .child(row().flex(1.0))
        .child(action("Close", toggle));
    column()
        .gap(6.0)
        .padding(14.0)
        .radius(12.0)
        .background(CARD)
        .on_tap(|| {})
        .child(
            line(title_of, "Tap an element")
                .font_size(15.0)
                .bold()
                .color(TITLE)
                .max_lines(1),
        )
        .child(line(details_of, "").font_size(13.0).color(DETAIL))
        .child(
            line(place_of, "")
                .font(&FontFamily::MONOSPACED)
                .font_size(12.0)
                .color(PLACE),
        )
        .child(buttons.padding_edges(Insets {
            top: 6.0,
            ..Insets::default()
        }))
}

fn action(name: &'static str, on_tap: impl FnMut() + 'static) -> Element {
    row()
        .align(Align::Center)
        .padding_edges(Insets::horizontal(12.0) + Insets::vertical(7.0))
        .radius(8.0)
        .background(BUTTON)
        .on_tap(on_tap)
        .child(text(name).font_size(13.0).bold().color(TITLE))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use aratu_ui::{Config, Headless, Input, Pointer, Replay, after, is_played, signal, tape_live};

    use super::*;

    fn app() -> Element {
        let save = row()
            .padding(12.0)
            .on_tap(|| panic!("a tap of the inspector is not one of the app"))
            .child(text("Save").font_size(15.0));
        column().fill().child(save).child(layer())
    }

    #[test]
    fn a_tap_tells_the_element_its_measures_and_its_place_in_the_code() {
        let mut app = Headless::new(390.0, 844.0, 1.0, app);
        toggle();
        app.settle();
        assert!(app.find("Tap an element").is_some());
        app.tap_at(20.0, 20.0);
        app.settle();
        let read = app.read().join("\n");
        assert!(
            read.contains("text \"Save\"") && read.contains("font 15"),
            "{read}"
        );
        assert!(read.contains("aratu-dylib/src/inspector.rs:"), "{read}");

        app.tap("Outer");
        app.settle();
        let read = app.read().join("\n");
        assert!(read.contains("padding 12 12 12 12"), "{read}");
        app.tap("Close");
        app.settle();
        assert!(app.find("Close").is_none());
    }

    #[test]
    fn a_session_has_nothing_of_what_a_finger_does_in_the_inspector() {
        let app = || {
            aratu_ui::run(Config::default(), || {
                let taps = signal(0);
                let inspect = || {
                    if !is_played() {
                        toggle();
                    }
                };
                after(Duration::from_millis(60), inspect);
                column()
                    .fill()
                    .on_tap(move || taps.update(|taps| *taps += 1))
                    .child(text(move || format!("{} taps", taps.get())))
                    .child(layer())
            })
        };
        let (x, y, pointer) = (100.0, 200.0, Pointer::Touch(1));
        let tap = |millis| {
            let at = Duration::from_millis(millis);
            [
                (at, Input::Down { x, y, pointer }),
                (at, Input::Up { x, y, pointer }),
            ]
        };
        let done = [20, 160].into_iter().flat_map(tap).collect();
        let lived = tape_live([300.0, 400.0], done, Duration::from_millis(300), app);
        assert!(lived.read.iter().any(|read| read.starts_with("Close")));
        toggle();
        let mut replay = Replay::of(&lived.tape, app).expect("a session");
        replay.play();
        assert_eq!(replay.read(), ["1 taps"]);
        assert_eq!(replay.difference(), None);
    }
}
