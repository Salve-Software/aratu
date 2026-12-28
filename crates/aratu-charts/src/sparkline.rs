//! A small line with nothing around it.

use std::rc::Rc;

use aratu_ui::canvas::canvas;
use aratu_ui::{
    Element, IntoItems, IntoProp, IntoText, Rect, Rgba, display_scale, is_right_to_left, memo,
};

use crate::colors;
use crate::data::Data;
use crate::look::{Kind, Look, Series};
use crate::marks::Marks;
use crate::said;
use crate::scales::Scales;
use crate::shown::Shown;
use crate::value::{Measured, Spot};

const HEIGHT: f32 = 32.0;
const LINE: f32 = 2.0;
const DOT: f32 = 3.0;

/// A small line that is being described. It becomes an element when it is given to a parent.
#[must_use = "a line does nothing until it is a child of an element"]
pub struct Sparkline {
    values: Box<dyn Fn() -> Vec<f64>>,
    color: Option<Box<dyn Fn() -> Rgba>>,
    label: Option<Box<dyn Fn() -> String>>,
}

/// A small line of values with a dot at the last, for a row of a list or beside a number. It goes from their
/// lowest to their highest, and is hidden from assistive technologies without a `label`.
pub fn sparkline<V: Measured + Clone + 'static, Kind>(
    values: impl IntoItems<V, Kind>,
) -> Sparkline {
    let values = values.into_items();
    Sparkline {
        values: Box::new(move || {
            values.with(|values| values.iter().map(|value| value.clone().read()).collect())
        }),
        color: None,
        label: None,
    }
}

impl Sparkline {
    /// Draws it in another color than the accent of the theme, as in red where it falls.
    pub fn color<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.color = Some(color.into_reader());
        self
    }

    /// Names it for assistive technologies, which then say its highest, its lowest and its last value.
    pub fn label<Kind>(mut self, label: impl IntoText<Kind>) -> Self {
        self.label = Some(label.into_text_reader());
        self
    }
}

impl From<Sparkline> for Element {
    fn from(line: Sparkline) -> Self {
        let Sparkline {
            values,
            color,
            label,
        } = line;
        let data = memo(move || {
            let values = values();
            let spots = (0..values.len()).map(|at| Spot::Number(at as f64));
            Rc::new(Data::new(
                spots.collect(),
                vec![values],
                &[Kind::Line],
                false,
            ))
        });
        let color = color.unwrap_or_else(|| Box::new(|| colors::nth(0)));
        let drawn = canvas(move |canvas| {
            let data = data.get();
            let Some([low, high]) = data.lowest_and_highest else {
                return;
            };
            let ([width, height], half) = (canvas.size(), if high > low { 0.0 } else { 0.5 });
            let scales = Scales {
                plot: Rect::new(DOT, DOT, width - 2.0 * DOT, height - 2.0 * DOT),
                reach: data.reach(),
                range: [low - half, high + half],
                is_mirrored: is_right_to_left(),
            };
            let marks = Marks {
                shown: &Shown::at_rest(&data, scales),
                is_smooth: false,
                width_of_a_column: 1.0 / display_scale(),
            };
            let color = color();
            marks.draw_line(canvas, 0, LINE, color);
            marks.draw_dot_at_the_last(canvas, DOT, color);
        });
        let line = drawn.height(HEIGHT);
        let Some(label) = label else {
            return line.accessibility_hidden();
        };
        let look = Look {
            series: vec![Series {
                name: String::new(),
                kind: Kind::Line,
                color: None,
            }],
            ..Look::default()
        };
        let value = move || data.with(|data| said::ends_without_places(&look, data));
        line.accessibility_label(label).accessibility_value(value)
    }
}
