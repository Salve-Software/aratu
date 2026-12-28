//! A ring of parts, with a sum in its middle.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;

use aratu_components::theme;
use aratu_ui::canvas::{Canvas, Path, Stroke, TextStyle, canvas};
use aratu_ui::{
    Curve, Element, Memo, Rgba, TapPosition, TextAlign, Weight, column, effect, memo,
    prefers_reduced_motion, row, untrack,
};

use super::legend::PartsView;
use super::whole::Whole;
use crate::way::Way;
use crate::words::Word;

const DIAMETER: f32 = 200.0;
const PART_OF_RING: f32 = 0.16;
const THICKER: f32 = 6.0;
const BETWEEN: f32 = 2.0;
const LEAST: f32 = 1.0;
const PART_FOR_LETTERS: f32 = 0.82;
const NARROWEST_LEGEND: f32 = 210.0;
const TURNS_IN: (f32, Curve) = (0.6, Curve::EASE_IN_OUT);

#[derive(Clone, PartialEq)]
struct Turn {
    whole: Rc<Whole>,
    shares_before: Vec<f64>,
    number: usize,
}

impl Turn {
    fn number(&self) -> Option<usize> {
        (self.number > 0).then_some(self.number)
    }

    fn shares(&self, part: f64) -> Vec<f64> {
        let shares = self.shares_before.iter().enumerate();
        let share = |(at, before): (usize, &f64)| before + (self.whole.share(at) - before) * part;
        shares.map(share).collect()
    }

    fn follow(whole: Memo<Rc<Whole>>, way: &Way) -> Memo<Self> {
        let (way, mut last): (Way, Option<Self>) = (way.clone(), None);
        memo(move || {
            let whole = whole.get();
            let shown = last.as_ref().map(|last| {
                let part = untrack(|| way.part_of(last.number()));
                (Rc::clone(&last.whole), last.shares(part))
            });
            let before = whole.parts.iter().map(|part| {
                let (whole, shares) = shown.as_ref()?;
                let at = whole
                    .parts
                    .iter()
                    .position(|other| other.name == part.name)?;
                Some(shares[at])
            });
            let moves = whole.sum > 0.0 && !untrack(prefers_reduced_motion);
            let turn = Self {
                shares_before: before.map(Option::unwrap_or_default).collect(),
                number: if moves {
                    last.as_ref().map_or(1, |last| last.number + 1)
                } else {
                    0
                },
                whole,
            };
            last = Some(turn.clone());
            turn
        })
    }
}

struct Ring {
    middle: [f32; 2],
    radius: f32,
    thick: f32,
}

impl Ring {
    fn new([width, height]: [f32; 2]) -> Self {
        let whole = width.min(height) - THICKER;
        let thick = whole * PART_OF_RING;
        Self {
            middle: [width / 2.0, height / 2.0],
            radius: (whole - thick) / 2.0,
            thick,
        }
    }

    // The parts go round with the clock, from the top.
    fn part_at(&self, at: [f32; 2], whole: &Whole) -> Option<usize> {
        let [x, y] = [0, 1].map(|side| at[side] - self.middle[side]);
        if (x.hypot(y) - self.radius).abs() > self.thick {
            return None;
        }
        let turn = f64::from((y.atan2(x) + FRAC_PI_2).rem_euclid(TAU) / TAU);
        let mut end = 0.0;
        (0..whole.parts.len()).find(|part| {
            end += whole.share(*part);
            turn < end
        })
    }

    fn say_that_there_is_nothing(&self, canvas: &mut Canvas) {
        let whole = Path::circle(self.middle, self.radius);
        canvas.stroke(&whole, Stroke::new(self.thick), theme::field());
        self.write(canvas, Word::NoData.text(), 15.0, theme::muted_text());
    }

    fn draw(&self, canvas: &mut Canvas, whole: &Whole, shares: &[f64], read: Option<usize>) {
        let is_one = shares.iter().filter(|share| **share > 0.0).count() < 2;
        let gap = if is_one { 0.0 } else { BETWEEN / self.radius };
        let mut from = -FRAC_PI_2;
        for (at, share) in shares.iter().enumerate() {
            let sweep = *share as f32 * TAU;
            if sweep > 0.0 {
                let drawn = (sweep - gap).max(LEAST / self.radius);
                let arc = Path::arc(self.middle, self.radius, from + gap / 2.0, drawn);
                let more = if read == Some(at) { THICKER } else { 0.0 };
                canvas.stroke(&arc, Stroke::new(self.thick + more), whole.color(at));
            }
            from += sweep;
        }
    }

    // No larger than it fits: a sum may be long, and the letters of the user large.
    fn write(&self, canvas: &mut Canvas, words: &str, size: f32, color: Rgba) {
        let style = |size: f32| {
            let style = TextStyle::new(size).weight(Weight::SEMIBOLD);
            style.tabular_figures().text_align(TextAlign::Center)
        };
        let room = (2.0 * self.radius - self.thick) * PART_FOR_LETTERS;
        let [width, _] = canvas.measure_text(words, style(size));
        let style = style(size * (room / width.max(1.0)).min(1.0));
        let style = style.text_align_vertical(TextAlign::Center);
        canvas.text(words, self.middle, style, color);
    }
}

pub(super) fn view(view: &PartsView, middle: Option<Element>) -> Element {
    let way = Way::new();
    let turn = Turn::follow(view.whole, &way);
    let begun = way.clone();
    effect(move || begun.begin(turn.with(Turn::number), TURNS_IN));

    let (own, taps) = (view.clone(), view.clone());
    let has_middle = middle.is_some();
    let drawn = canvas(move |canvas| {
        let turn = turn.get();
        let (whole, ring, read) = (&turn.whole, Ring::new(canvas.size()), own.read());
        if whole.sum <= 0.0 {
            return ring.say_that_there_is_nothing(canvas);
        }
        ring.draw(
            canvas,
            whole,
            &turn.shares(way.part_of(turn.number())),
            read,
        );
        if !has_middle {
            let sum = read.map_or(whole.sum, |at| whole.parts[at].amount);
            ring.write(canvas, &(own.write)(sum), 24.0, theme::text());
        }
    });
    let whole = view.whole;
    let tap = move |TapPosition { about, size }: TapPosition| {
        let at = [0, 1].map(|side| about[side] + size[side] / 2.0);
        taps.tap(whole.with_untracked(|whole| Ring::new(size).part_at(at, whole)));
    };
    let ring = column()
        .height(DIAMETER)
        .min_width(DIAMETER)
        .flex(1.0)
        .center()
        .on_tap_at(tap)
        .child(drawn.absolute().inset(0.0))
        .children(middle);
    let legend = view.legend().min_width(NARROWEST_LEGEND).flex(1.0);
    row().wrap().gap(16.0).child(ring).child(legend)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::whole::tests::whole;

    #[test]
    fn a_tap_on_the_ring_finds_the_part_there() {
        let whole = whole(&[("Food", 25.0), ("Rent", 50.0), ("Fun", 25.0)]);
        let ring = Ring::new([200.0, 200.0]);
        let at = |turn: f32| {
            let (down, across) = (turn * TAU - FRAC_PI_2).sin_cos();
            [100.0 + ring.radius * across, 100.0 + ring.radius * down]
        };
        let parts = [0.01, 0.24, 0.26, 0.74, 0.76, 0.99].map(|turn| ring.part_at(at(turn), &whole));
        assert_eq!(parts, [0, 0, 1, 1, 2, 2].map(Some));
        assert_eq!(ring.part_at([100.0, 100.0], &whole), None);
        assert_eq!(ring.part_at([1.0, 1.0], &whole), None);
    }
}
