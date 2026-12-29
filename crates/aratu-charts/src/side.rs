//! The values beside a chart: round steps, and as much room as they take.

use aratu_ui::number;

use crate::layout::{Asked, GAP};
use crate::look::Kind;
use crate::places::Label;
use crate::steps::Steps;

const ROWS_FOR_A_STEP: f32 = 2.0;
const MOST_STEPS: f32 = 5.0;
const MOST_OF_THE_WIDTH: f32 = 0.45;

pub(crate) struct Side {
    pub(crate) labels: Vec<Label>,
    pub(crate) range: [f64; 2],
    pub(crate) width: f32,
}

// What has a length begins at zero, and so do lines that are no farther from it than they are high.
fn range_of(asked: &Asked) -> [f64; 2] {
    let known = asked
        .levels
        .iter()
        .copied()
        .filter(|level| level.is_finite());
    let known = known.chain(asked.data.lowest_and_highest.into_iter().flatten());
    let ends = known.fold(None, |ends: Option<[f64; 2]>, value| {
        let [low, high] = ends.unwrap_or([value; 2]);
        Some([low.min(value), high.max(value)])
    });
    let Some([low, high]) = ends else {
        return [0.0, 1.0];
    };
    let has_lengths = asked.look.has(Kind::Bars) || asked.look.has(Kind::Area);
    if has_lengths || low.abs().min(high.abs()) <= high - low {
        [low.min(0.0), high.max(0.0)]
    } else {
        [low, high]
    }
}

impl Side {
    pub(crate) fn new(asked: &Asked, height: f32) -> Self {
        let most = height / (asked.row() * ROWS_FOR_A_STEP);
        let steps = Steps::around(range_of(asked), most.clamp(2.0, MOST_STEPS) as usize);
        let label = |at| Label {
            at,
            text: asked.look.written_on_the_scale(at, steps.decimals()),
        };
        let mut labels: Vec<Label> = steps.all().map(label).collect();
        without_cents(&mut labels);
        let widths = labels.iter().map(|label| asked.width_of(&label.text) + GAP);
        let mut width = widths.fold(0.0, f32::max);
        if asked.data.is_empty() || width > asked.size[0] * MOST_OF_THE_WIDTH {
            for label in &mut labels {
                label.text.clear();
            }
            width = 0.0;
        }
        Self {
            labels,
            range: [steps.low, steps.high],
            width,
        }
    }

    pub(crate) fn leave_out_what_has_no_room(&mut self, height: f32, row: f32) {
        let steps = self.labels.len().saturating_sub(1).max(1);
        let every = (row * steps as f32 / height).ceil().max(1.0) as usize;
        for (at, label) in self.labels.iter_mut().enumerate() {
            if at % every != 0 {
                label.text.clear();
            }
        }
    }
}

// "R$2,000.00" says no more than "R$2,000" on a scale where no step has cents.
fn without_cents(labels: &mut [Label]) {
    let decimal = number(0.0, 1);
    let mut signs = decimal.chars();
    let (Some(zero), Some(sign)) = (signs.next(), signs.next()) else {
        return;
    };
    let cents_of = |text: &str| {
        let from = text.rfind(sign)?;
        let after = &text[from + sign.len_utf8()..];
        let zeros = after.chars().take_while(|letter| *letter == zero).count();
        let is_more = after.chars().nth(zeros).is_some_and(char::is_numeric);
        (zeros > 0 && !is_more).then(|| from..from + sign.len_utf8() + zeros * zero.len_utf8())
    };
    let cents: Option<Vec<_>> = labels.iter().map(|label| cents_of(&label.text)).collect();
    for (label, cents) in labels.iter_mut().zip(cents.unwrap_or_default()) {
        label.text.replace_range(cents, "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cents_are_only_written_where_a_step_has_some() {
        let written = |texts: [&str; 3]| {
            let label = |text: &str| Label {
                at: 0.0,
                text: text.into(),
            };
            let mut labels = texts.map(label);
            without_cents(&mut labels);
            labels.map(|label| label.text)
        };
        assert_eq!(
            written(["R$0.00", "R$1,000.00", "R$2,000.00"]),
            ["R$0", "R$1,000", "R$2,000"]
        );
        assert_eq!(
            written(["0.00 €", "2.50 €", "5.00 €"]),
            ["0.00 €", "2.50 €", "5.00 €"]
        );
        assert_eq!(written(["0", "1,000", "2,000"]), ["0", "1,000", "2,000"]);
    }
}
