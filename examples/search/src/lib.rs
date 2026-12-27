//! A list of 100,000 names, filtered on another thread as the user types.

mod names;

use std::sync::Arc;

use aratu::{
    Config, Element, Error, Insets, Rgba, Signal, Span, background, column, effect, light_dark,
    list, one_of, rich, row, safe_area, signal, span, spawn, text, text_input, text_scale,
};
use support::Arguments;

use names::{Matches, Names};

const ACCENT: Rgba = Rgba::hex(0x0d9488);

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    let config = Config {
        title: "Aratu: search".into(),
        size: (420.0, 640.0),
        dark_background: Some(Rgba::hex(0x0f172a)),
        ..Config::default()
    };
    options.run(config, screen)
}

fn text_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0x0f172a), Rgba::hex(0xf1f5f9))
}

fn muted_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0x64748b), Rgba::hex(0x94a3b8))
}

fn highlight(name: &str, query: &str) -> Vec<Span> {
    let start = name.to_ascii_lowercase().find(query);
    let Some(start) = start.filter(|_| !query.is_empty()) else {
        return vec![span(name)];
    };
    let end = start + query.len();
    vec![
        span(&name[..start]),
        span(&name[start..end]).bold().color(ACCENT),
        span(&name[end..]),
    ]
}

fn search_field(query: Signal<String>) -> Element {
    text_input(query)
        .placeholder("Search the names")
        .font_size(18.0)
        .color(text_color())
        .tint(ACCENT)
        .padding(12.0)
        .radius(10.0)
        .border(1.0, light_dark(Rgba::hex(0xcbd5e1), Rgba::hex(0x334155)))
}

// The task belongs to the effect that calls this, so a new query cancels the last search.
fn search(names: Arc<Names>, query: String, matches: Signal<Matches>) {
    spawn(async move {
        matches.set(background(move || names.search(&query)).await);
    });
}

fn screen() -> Element {
    let query = signal(String::new());
    let names = signal(None::<Arc<Names>>);
    let matches = signal(Matches::default());
    spawn(async move {
        let generated = background(Names::generate).await;
        names.set(Some(Arc::new(generated)));
    });
    effect(move || {
        if let Some(names) = names.get() {
            search(names, query.get(), matches);
        }
    });

    let count = move || matches.with(|matches| matches.indices.len());
    let status = text(move || match count() {
        0 if names.with(Option::is_none) => "Making the names up".to_owned(),
        1 => "One name".to_owned(),
        count => format!("{count} names"),
    });
    let name = move |index: Signal<usize>| {
        let spans = move || {
            names.with(|names| {
                let names = names.as_ref()?;
                matches.with(|matches| {
                    let index = *matches.indices.get(index.get())?;
                    Some(highlight(names.get(index), &matches.query))
                })
            })
        };
        let label = rich(move || spans().unwrap_or_default());
        row()
            .center()
            .child(label.font_size(16.0).color(text_color()).grow(1.0))
    };
    let rows = move |scale: f32| {
        let height = 44.0 * scale;
        list(count, height, move |index| name(index).height(height))
    };
    column()
        .fill()
        .padding_edges(|| safe_area() + Insets::all(20.0))
        .gap(12.0)
        .child(search_field(query))
        .child(status.font_size(13.0).color(muted_color()))
        .child(one_of(text_scale, rows).flex(1.0))
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

#[cfg(test)]
mod tests {
    use aratu::Headless;

    use super::*;

    #[test]
    fn the_list_follows_the_last_query() {
        let mut app = Headless::new(400.0, 800.0, 1.0, screen);
        assert_eq!(app.read()[1], "Making the names up");
        app.settle();
        assert_eq!(app.read()[1], "100000 names");

        app.tap("Search the names");
        app.type_text("s");
        app.type_text("iri");
        app.settle();
        let labels = app.read();
        let count = labels[1].split(' ').next().map(str::parse::<usize>);
        assert!(matches!(count, Some(Ok(1..25_000))), "{labels:?}");
        assert!(labels[2..].iter().all(|name| name.contains("Siri")));

        app.type_text(" yara");
        app.settle();
        assert_eq!(app.read()[1..], ["0 names"]);
    }

    #[test]
    fn nothing_is_wrong_on_any_phone() {
        aratu::explorer::explore(|| run(Arguments::from_script(None)));
    }
}
