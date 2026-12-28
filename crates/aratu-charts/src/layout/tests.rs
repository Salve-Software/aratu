use aratu_ui::Date;

use super::*;
use crate::look::{Kind, Level, Series};
use crate::names::MARK;
use crate::under::left_of;
use crate::value::Spot;

const LETTER: f32 = 6.6;
const ROW: f32 = 15.0;

// Letters are as wide as each other, and lines are broken at spaces.
fn measure(scale: f32) -> impl Fn(&str, Option<f32>) -> [f32; 2] {
    move |text, widest| {
        let width = |text: &str| text.chars().count() as f32 * LETTER * scale;
        let Some(widest) = widest else {
            return [width(text), ROW * scale];
        };
        let (mut lines, mut line) = (1, 0.0);
        for word in text.split(' ') {
            let own = width(word) + if line > 0.0 { LETTER * scale } else { 0.0 };
            if line > 0.0 && line + own > widest {
                (lines, line) = (lines + 1, width(word));
            } else {
                line += own;
            }
        }
        [widest, lines as f32 * ROW * scale]
    }
}

struct Dice(u32);

impl Dice {
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as usize % count
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }
}

fn look(dice: &mut Dice) -> Look {
    let names = ["Food", "Going out", "R", "Rent and all the rest of it"];
    let kinds = [Kind::Line, Kind::Bars, Kind::Area];
    let kind = dice.one_of(&kinds);
    let series = (0..=dice.below(4)).map(|at| Series {
        name: names[at].into(),
        kind,
        color: None,
    });
    let level = |_| Level {
        name: "A day".into(),
        value: Box::new(|| 0.0),
    };
    Look {
        series: series.collect(),
        levels: (0..dice.below(2)).map(level).collect(),
        is_stacked: dice.below(2) == 0,
        ..Look::default()
    }
}

fn data(dice: &mut Dice, look: &Look) -> Data {
    let count = dice.one_of(&[1, 2, 5, 7, 12, 30, 90, 400]);
    let first = Date::new(2025, 9, 14).expect("a day");
    let names = ["Food", "Rent", "Going out", "Health", "Trains and buses"];
    let step = dice.one_of(&[1, 1, 1, 7, 30]);
    let what = dice.below(3);
    let spot = |at: usize| match what {
        0 => Spot::Name(names[at % names.len()].into()),
        1 => Spot::Number(at as f64 * 2.5),
        _ => Spot::Day(first.add_days(at as i32 * step)),
    };
    let size = dice.one_of(&[1.0, 100.0, 1e6]);
    let below = dice.one_of(&[0, 0, 40]) as f64;
    let mut values = || {
        let values = (0..count).map(|_| (dice.below(100) as f64 - below) * size);
        values.collect::<Vec<_>>()
    };
    let series = look.series.iter().map(|_| values()).collect();
    let kinds: Vec<Kind> = look.kinds().collect();
    Data::new(
        (0..count).map(spot).collect(),
        series,
        &kinds,
        look.is_stacked,
    )
}

fn check(asked: &Asked, layout: &Layout) {
    let [width, height] = asked.size;
    let row = asked.row();
    let plot = layout.scales.plot;
    let is_apart = |ends: &mut Vec<[f32; 2]>, whole: f32, gap: f32| {
        ends.sort_by(|one, other| one[0].total_cmp(&other[0]));
        let is_inside = |end: &[f32; 2]| end[0] >= -0.5 && end[1] <= whole + 0.5;
        ends.iter().all(is_inside) && ends.windows(2).all(|pair| pair[1][0] - pair[0][1] >= gap)
    };
    let mut places: Vec<[f32; 2]> = (layout.places.iter())
        .map(|label| {
            let middle = layout.scales.x(label.at);
            if let Some(widest) = layout.widest_name {
                return [middle - widest / 2.0, middle + widest / 2.0];
            }
            let own = asked.width_of(&label.text);
            let left = left_of(middle, own, width);
            [left, left + own]
        })
        .collect();
    assert!(is_apart(&mut places, width, 4.0), "{places:?}");

    let around = |middle: f32| [middle - row / 2.0, middle + row / 2.0];
    let written = layout.values.iter();
    let written = written.filter(|label| !label.text.is_empty());
    let mut values: Vec<_> = written
        .map(|label| around(layout.scales.y(label.at)))
        .collect();
    assert!(is_apart(&mut values, height, 0.0), "{values:?}");
    let widest = layout
        .values
        .iter()
        .map(|label| asked.width_of(&label.text));
    let widest = widest.fold(0.0, f32::max);
    let beside = if asked.is_mirrored {
        width - plot.x - plot.w
    } else {
        plot.x
    };
    assert!(widest <= beside, "{widest} in {beside}");

    for name in &layout.names {
        let own = asked.width_of(asked.look.name(name.of));
        let own = own + if name.has_mark { MARK + GAP } else { 0.0 };
        let end = if asked.is_mirrored {
            width - name.x + own
        } else {
            name.x + own
        };
        assert!(end <= width + 0.5 || own > width, "{name:?} ends at {end}");
        assert!(name.middle - row / 2.0 >= -0.5, "{name:?}");
        assert!(name.has_mark == (name.middle + row / 2.0 <= plot.y - row / 2.0 + 0.5));
    }
    let bottom = plot.y + plot.h + layout.under;
    let lines = if layout.widest_name.is_some() {
        2.0
    } else {
        1.0
    };
    assert!(bottom + lines * row <= height + 0.5, "{bottom} of {height}");
    assert!(plot.w >= width / 5.0, "{plot:?} of {width}");
}

#[test]
fn no_label_is_on_another_nor_cut_on_any_phone() {
    let mut dice = Dice(7);
    for turn in 0..4_000 {
        let look = look(&mut dice);
        let data = data(&mut dice, &look);
        let scale = dice.one_of(&[0.85, 1.0, 1.3, 2.0]);
        let widths = [250.0, 330.0, 420.0, 760.0];
        let measure = measure(scale);
        let levels = vec![50.0; look.levels.len()];
        let asked = Asked {
            size: [dice.one_of(&widths), dice.one_of(&[180.0, 220.0, 340.0])],
            is_mirrored: dice.below(2) == 0,
            data: &data,
            look: &look,
            levels: &levels,
            length_in_sight: None,
            measure_in_lines_of: &measure,
        };
        let layout = Layout::new(&asked);
        let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            check(&asked, &layout);
        }));
        assert!(
            checked.is_ok(),
            "turn {turn}, {:?} at {scale}: {layout:#?}",
            asked.size
        );
    }
}
