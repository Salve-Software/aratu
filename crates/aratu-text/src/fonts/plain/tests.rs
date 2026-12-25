use std::path::PathBuf;

use aratu_fonts::FontSource;
use harfrust::{Feature, GlyphPosition, Script, Tag};

use super::{PlainWords, is_as_expected};
use crate::fonts::shaping::{ShapedGlyph, ShapingRun};
use crate::fonts::{FontRequest, Fonts};

const SIGNS: &str = "0123456789.,:;-/()%$\u{2013}\u{2014}\u{2019}\u{201c}\u{2026}\u{20ac}";
const PIECES: [&str; 16] = [
    "ffi",
    "fl",
    "tt",
    "Th",
    "->",
    "!=",
    "12:30",
    "3x4",
    "...",
    "--",
    "1/2",
    "A-B",
    "ij",
    "fj",
    "\u{2019}s",
    "e\u{301}",
];

struct Typist {
    fonts: Fonts,
    cut: u16,
    features: Vec<Feature>,
}

impl Typist {
    fn new(file: &str, weight: u16) -> Self {
        let mut fonts = Fonts::new();
        let request = FontRequest {
            weight,
            size: 17,
            ..FontRequest::default()
        };
        let source = FontSource::from(PathBuf::from(file));
        let cut = fonts.font_from(&source, request);
        Self {
            cut: cut.unwrap_or_else(|| panic!("{file} is not a font")),
            fonts,
            features: vec![Feature::new(Tag::new(b"trak"), 0, ..)],
        }
    }

    fn run(&self, word: &str) -> ShapingRun {
        let is_in = |from: char, to: char| word.chars().any(|letter| (from..=to).contains(&letter));
        let script = match word {
            _ if is_in('\u{370}', '\u{3ff}') => Some(Script::GREEK),
            _ if is_in('\u{400}', '\u{4ff}') => Some(Script::CYRILLIC),
            _ if word.chars().any(char::is_alphabetic) => Some(Script::LATIN),
            _ => None,
        };
        ShapingRun {
            bytes: 0..word.len(),
            font: self.cut,
            script,
            tells_kerning: true,
        }
    }

    fn shape(&mut self, word: &str) -> Vec<ShapedGlyph> {
        let (run, mut glyphs) = (self.run(word), Vec::new());
        (self.fonts).shape(word, &run, false, &self.features, &mut glyphs);
        glyphs
    }

    fn shape_whole(&mut self, word: &str) -> Vec<ShapedGlyph> {
        for plan in &mut self.fonts.instances[usize::from(self.cut)].plans {
            plan.plain_words = PlainWords::default();
        }
        self.shape(word)
    }

    fn ask_for(&mut self, features: &[(&[u8; 4], u32)]) {
        let features = features.iter();
        let features = features.map(|(tag, value)| Feature::new(Tag::new(tag), *value, ..));
        self.features.extend(features);
    }

    fn would_compose(&self, word: &str) -> bool {
        let run = self.run(word);
        let plans = self.fonts.instances[usize::from(self.cut)].plans.iter();
        let mut own = plans.filter(|plan| plan.shaping.script() == run.script);
        own.any(|plan| (plan.plain_words).compose(word, &run, 1_000.0, &mut Vec::new()))
    }
}

struct Words(u64);

impl Words {
    fn below(&mut self, count: usize) -> usize {
        self.0 = (self.0)
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) as usize % count
    }

    fn of(&mut self, letters: &[char]) -> String {
        let length = 1 + self.below(8);
        (0..length)
            .map(|_| letters[self.below(letters.len())])
            .collect()
    }

    fn any(&mut self) -> String {
        let letters = |from: char, to: char| -> Vec<char> {
            (from..=to)
                .filter(|letter| letter.is_alphabetic())
                .collect()
        };
        match self.below(8) {
            0 => self.of(&letters('\u{386}', '\u{3ce}')),
            1 => self.of(&letters('\u{400}', '\u{45f}')),
            2 => self.of(&letters('a', '\u{24f}')),
            3 => self.of(&SIGNS.chars().collect::<Vec<_>>()),
            4 => self.of(&('!'..='~').collect::<Vec<_>>()),
            5 => {
                let start = self.of(&letters('a', 'z'));
                start + PIECES[self.below(PIECES.len())]
            }
            _ => self.of(&letters('a', 'z')),
        }
    }
}

fn supplemental(name: &str) -> String {
    format!("/System/Library/Fonts/Supplemental/{name}")
}

#[test]
fn a_word_put_together_is_as_one_that_is_shaped_whole() {
    let system = [
        "SFNS.ttf",
        "SFNSMono.ttf",
        "NewYork.ttf",
        "HelveticaNeue.ttc",
    ];
    let system = system.map(|name| format!("/System/Library/Fonts/{name}"));
    let others = ["Rockwell.ttc", "STIXTwoText.ttf", "Georgia.ttf"].map(supplemental);
    let other_features: [&[(&[u8; 4], u32)]; 3] =
        [&[], &[(b"liga", 0), (b"clig", 0)], &[(b"tnum", 1)]];
    for file in system.iter().chain(&others) {
        for (weight, more) in [400, 700, 400].into_iter().zip(other_features) {
            let mut words = Words(u64::from(weight));
            let [mut learning, mut whole] = [(); 2].map(|()| Typist::new(file, weight));
            for typist in [&mut learning, &mut whole] {
                typist.ask_for(more);
            }
            for _ in 0..1_500 {
                let word = words.any();
                let (own, wanted) = (learning.shape(&word), whole.shape_whole(&word));
                assert_eq!(own, wanted, "{word} in {file} at {weight} with {more:?}");
            }
        }
    }
}

#[test]
fn few_new_words_of_plain_letters_are_shaped_whole() {
    let letters: Vec<char> = "etaoinshrdlucmfwypvbgk".chars().collect();
    let mut words = Words(7);
    for file in [
        "/System/Library/Fonts/SFNS.ttf",
        &supplemental("Rockwell.ttc"),
    ] {
        let mut typist = Typist::new(file, 400);
        for _ in 0..1_500 {
            typist.shape(&words.of(&letters));
        }
        let new: Vec<String> = (0..1_000).map(|_| words.of(&letters)).collect();
        let plain = new.iter().filter(|word| typist.would_compose(word)).count();
        assert!(plain > 950, "{plain} of 1,000 in {file}");
    }
}

#[test]
fn letters_that_join_or_change_next_to_others_are_left_to_the_font() {
    let mut book = Typist::new(&supplemental("Rockwell.ttc"), 400);
    let mut system = Typist::new("/System/Library/Fonts/SFNS.ttf", 400);
    for turn in 100..300 {
        for word in ["fish", "after", "ice"] {
            book.shape(&format!("{word}{turn}"));
        }
        for time in [format!("{turn}:30"), format!("{turn}.30")] {
            system.shape(&time);
        }
    }
    assert!(book.would_compose("after") && book.would_compose("ice"));
    assert!(!book.would_compose("fish"));
    assert_eq!(book.shape("fi").len(), 1, "a ligature");
    assert!(system.would_compose("100.30") && !system.would_compose("100:30"));
}

#[test]
fn features_that_an_app_asks_for_are_among_the_rules() {
    let mut spaced = Typist::new(&supplemental("Rockwell.ttc"), 400);
    spaced.ask_for(&[(b"liga", 0), (b"clig", 0)]);
    let mut tabular = Typist::new("/System/Library/Fonts/SFNS.ttf", 400);
    tabular.ask_for(&[(b"tnum", 1)]);
    for turn in 100..300 {
        spaced.shape(&format!("fish{turn}"));
        tabular.shape(&turn.to_string());
        tabular.shape(&format!("a{}", turn % 10));
        tabular.shape("tide");
    }
    assert!(spaced.would_compose("fish"));
    assert!(tabular.would_compose("tide") && !tabular.would_compose("200"));
}

#[test]
fn a_font_with_rules_of_other_kinds_shapes_all_of_its_words() {
    for file in ["BigCaslon.ttf", "Arial.ttf"].map(supplemental) {
        let mut typist = Typist::new(&file, 400);
        (0..300).for_each(|_| drop(typist.shape("tide")));
        assert!(!typist.would_compose("tide"), "{file}");
    }
}

#[test]
fn words_that_go_to_the_left_are_left_to_the_font() {
    let mut typist = Typist::new("/System/Library/Fonts/SFNS.ttf", 400);
    for _ in 0..300 {
        let run = typist.run("noon");
        let features = typist.features.clone();
        (typist.fonts).shape("noon", &run, true, &features, &mut Vec::new());
    }
    assert!(!typist.would_compose("noon"));
}

#[test]
fn a_word_is_not_as_expected_if_anything_else_moved_its_letters() {
    let mut typist = Typist::new("/System/Library/Fonts/SFNS.ttf", 400);
    (0..200).for_each(|_| drop(typist.shape("tide")));
    let mut plans = typist.fonts.instances[usize::from(typist.cut)].plans.iter();
    let tables = plans.find_map(|plan| plan.plain_words.tables.as_ref());
    let tables = tables.expect("words were learned");
    let letters: Vec<_> = "tide"
        .chars()
        .filter_map(|letter| tables.letter(letter))
        .collect();
    let changes: [fn(&mut GlyphPosition); 4] = [
        |_| (),
        |at| at.x_advance += 1,
        |at| at.x_offset += 1,
        |at| at.y_offset += 1,
    ];
    let expected = changes.map(|change| {
        typist.shape_whole("tide");
        let shaped = &mut typist.fonts.buffer;
        shaped
            .glyph_positions_mut()
            .last_mut()
            .into_iter()
            .for_each(change);
        is_as_expected(shaped, &letters)
    });
    assert_eq!(expected, [true, false, false, false]);
}

#[test]
fn a_font_whose_rules_were_read_wrong_goes_on_shaping_its_words() {
    let file = "/System/Library/Fonts/HelveticaNeue.ttc";
    let [mut learning, mut whole] = [(); 2].map(|()| Typist::new(file, 400));
    let mut words = Words(11);
    let face = usize::from(learning.fonts.instances[usize::from(learning.cut)].face);
    let features = learning.features.clone();
    let free = learning.fonts.faces[face].free_letters(&features);
    free.read_no_rules();
    for _ in 0..1_500 {
        let word = words.any();
        assert_eq!(learning.shape(&word), whole.shape_whole(&word), "{word}");
    }
    let plans = &learning.fonts.instances[usize::from(learning.cut)].plans;
    assert!(plans.iter().any(|plan| plan.plain_words.is_off));
}
