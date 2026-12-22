//! A list of names that shows the ones with what is typed in them, found on another thread.

use std::ops::Range;
use std::sync::Arc;

use aratu_ui::{
    Appearance, Config, Element, Insets, Rgba, Signal, Span, appearance, background, column,
    effect, list, rich, row, safe_area, signal, span, spawn, text, text_input,
};

/// How many names there are.
pub const NAMES: usize = 100_000;

const FIRST: &str = "Ana Bento Caio Dalva Edu Flora Gil Helena Iara Joana Kauê Lia Malu Nilo Olga \
                     Pedro Quirino Rita Samir Tainá Ubirajara Vera Wagner Xavier Yara Zeca";
const MIDDLE: &str = "de da dos Alves Braga Couto Dias Esteves Farias Gomes Horta Ivo Jardim Klein";
const LAST: &str = "Lima Mangueira Nunes Ostra Pinto Queiroz Ramos Siri Tavares Uchoa Vieira \
                    Werneck Ximenes Yamada Zanetti Aratu Baiacu Caranguejo Guaiamum";

/// The names, one after another in a text, and where each of them is.
pub struct Names {
    text: String,
    folded: String,
    places: Vec<Range<usize>>,
}

impl Names {
    /// Makes up so many names, the same ones every time.
    pub fn new(count: usize) -> Self {
        let [first, middle, last] =
            [FIRST, MIDDLE, LAST].map(|part| part.split_whitespace().collect::<Vec<_>>());
        let mut names = Self {
            text: String::new(),
            folded: String::new(),
            places: Vec::with_capacity(count),
        };
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        for _ in 0..count {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let pick = |of: &[&'static str], shift: u32| of[(seed >> shift) as usize % of.len()];
            let start = names.text.len();
            for (at, part) in [pick(&first, 8), pick(&middle, 24), pick(&last, 40)]
                .into_iter()
                .enumerate()
            {
                if at > 0 {
                    names.text.push(' ');
                }
                names.text.push_str(part);
            }
            names.places.push(start..names.text.len());
            names.text.push('\n');
        }
        names.folded = names.text.to_ascii_lowercase();
        names
    }

    pub fn get(&self, at: usize) -> &str {
        self.places
            .get(at)
            .map_or("", |place| &self.text[place.clone()])
    }

    /// The names that have some words in them, whatever the case.
    pub fn having(&self, words: &str) -> Found {
        let words = words.trim().to_ascii_lowercase();
        let has = |place: &Range<usize>| self.folded[place.clone()].contains(&words);
        let places = self.places.iter().zip(0..);
        let names = places.filter_map(|(place, at)| has(place).then_some(at));
        Found {
            names: names.collect(),
            words,
        }
    }
}

/// Which names have some words in them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub words: String,
    pub names: Vec<u32>,
}

impl Found {
    /// A name with the words found in it set apart.
    fn mark(&self, name: &str) -> Vec<Span> {
        let folded = name.to_ascii_lowercase();
        let Some(at) = folded.find(&self.words).filter(|_| !self.words.is_empty()) else {
            return vec![span(name)];
        };
        let (before, rest) = name.split_at(at);
        let (words, after) = rest.split_at(self.words.len());
        vec![span(before), span(words).bold().color(ACCENT), span(after)]
    }
}

const ACCENT: Rgba = Rgba::hex(0x0d9488);

fn shade(light: u32, dark: u32) -> impl Fn() -> Rgba + Copy {
    move || {
        Rgba::hex(match appearance() {
            Appearance::Light => light,
            Appearance::Dark => dark,
        })
    }
}

/// The field, how many names it found, and the names. Each letter typed leaves the search before it.
pub fn screen(words: Signal<String>) -> Element {
    let ink = shade(0x0f172a, 0xf1f5f9);
    let muted = shade(0x64748b, 0x94a3b8);
    let names = signal(None::<Arc<Names>>);
    let found = signal(Found::default());
    spawn(async move {
        let made = background(|| Names::new(NAMES)).await;
        names.update(|names| *names = Some(Arc::new(made)));
    });
    effect(move || {
        let Some(names) = names.get() else { return };
        let words = words.get();
        spawn(async move {
            let having = background(move || names.having(&words)).await;
            found.set(having);
        });
    });
    let name = move |index: Signal<usize>| {
        let shown = move || {
            found.with(|found| {
                let at = found.names.get(index.get()).copied();
                let name = |names: &Option<Arc<Names>>| {
                    Some(found.mark(names.as_ref()?.get(at? as usize)))
                };
                names.with(name).unwrap_or_default()
            })
        };
        row()
            .height(44.0)
            .center()
            .child(rich(shown).font_size(16.0).color(ink).grow(1.0))
    };
    let count = move || found.with(|found| found.names.len());
    column()
        .fill()
        .padding_edges(|| safe_area() + Insets::all(20.0))
        .gap(12.0)
        .child(
            text_input(words)
                .placeholder("Search the names")
                .font_size(18.0)
                .color(ink)
                .tint(ACCENT)
                .padding(12.0)
                .radius(10.0)
                .border(1.0, shade(0xcbd5e1, 0x334155)),
        )
        .child(
            text(move || match count() {
                0 if names.with(Option::is_none) => String::from("Making the names up"),
                1 => String::from("One name"),
                count => format!("{count} names"),
            })
            .font_size(13.0)
            .color(muted),
        )
        .child(list(count, 44.0, name).grow(1.0).shrink(1.0))
}

pub fn config() -> Config {
    Config {
        title: "Aratu: search".into(),
        size: (420.0, 640.0),
        dark_background: Some(Rgba::hex(0x0f172a)),
        ..Config::default()
    }
}

aratu_ui::android_main!(|| aratu_ui::run(config(), || screen(signal(String::new()))));

#[cfg(test)]
mod tests {
    use aratu_ui::Headless;

    use super::*;

    #[test]
    fn what_is_typed_is_found_whatever_was_sought_before() {
        let words = signal(String::new());
        let mut app = Headless::new(400.0, 800.0, 1.0, move || screen(words));
        assert_eq!(app.read()[1], "Making the names up");
        app.settle();
        assert_eq!(app.read()[1], "100000 names");

        app.tap("Search the names");
        app.type_text("s");
        app.type_text("iri");
        app.settle();
        let read = app.read();
        let count = read[1].split(' ').next().map(str::parse::<usize>);
        assert!(matches!(count, Some(Ok(1..25_000))), "{read:?}");
        assert!(read[2..].iter().all(|name| name.contains("Siri")));

        app.type_text(" yara");
        app.settle();
        assert_eq!(app.read()[1..], ["0 names"]);
    }
}
