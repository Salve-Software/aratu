//! A chart that is being described, and the element that it becomes.

use std::rc::Rc;

use aratu_ui::{Element, IntoItems, IntoProp, IntoText, Items, Rgba, Signal, memo, text_scale};

use crate::data::Data;
use crate::look::{Kind, Level, Look, Series};
use crate::value::{Along, Measured, Spot};
use crate::view::{Described, view};

const HEIGHT: f32 = 220.0;
const MORE_FOR_LETTERS_OF_TWICE_THE_SIZE: f32 = 60.0;

type Reader<T, R> = Box<dyn Fn(&T) -> R>;

/// A chart that is being described. It becomes an element when it is given to a parent.
#[must_use = "a chart does nothing until it is a child of an element"]
pub struct Chart<T> {
    items: Items<T>,
    along: Reader<T, Spot>,
    values: Vec<Reader<T, f64>>,
    look: Look,
    visible: Option<usize>,
    selected: Option<Signal<Option<usize>>>,
    label: Option<Box<dyn Fn() -> String>>,
    height: Option<f32>,
}

/// A chart of items, by where each is from one side to the other: its day, its moment, a number or its
/// name. What it shows of them is `line`, `area` or `bars`.
pub fn chart<T: 'static, A: Along, Kind>(
    items: impl IntoItems<T, Kind>,
    along: impl Fn(&T) -> A + 'static,
) -> Chart<T> {
    Chart {
        items: items.into_items(),
        along: Box::new(move |item| along(item).spot()),
        values: Vec::new(),
        look: Look::default(),
        visible: None,
        selected: None,
        label: None,
        height: None,
    }
}

impl<T: 'static> Chart<T> {
    /// A line through a value of each item, with its name. It ends where a value is missing, and begins
    /// again after it.
    pub fn line<V: Measured>(
        self,
        name: impl Into<String>,
        value: impl Fn(&T) -> V + 'static,
    ) -> Self {
        self.series(Kind::Line, name.into(), value)
    }

    /// A line that is filled down to zero.
    pub fn area<V: Measured>(
        self,
        name: impl Into<String>,
        value: impl Fn(&T) -> V + 'static,
    ) -> Self {
        self.series(Kind::Area, name.into(), value)
    }

    /// A bar for each item. Those of one day or one name are one bar, which is as high as all of them, so
    /// that `|item| item.date.start_of_month()` in `chart` has a bar for each month.
    pub fn bars<V: Measured>(
        self,
        name: impl Into<String>,
        value: impl Fn(&T) -> V + 'static,
    ) -> Self {
        self.series(Kind::Bars, name.into(), value)
    }

    fn series<V: Measured>(
        mut self,
        kind: Kind,
        name: String,
        value: impl Fn(&T) -> V + 'static,
    ) -> Self {
        self.values.push(Box::new(move |item| value(item).read()));
        self.look.series.push(Series {
            name,
            kind,
            color: None,
        });
        self
    }

    /// Paints the last line, area or bars in another color than the next of the eight.
    pub fn color<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        if let Some(series) = self.look.series.last_mut() {
            series.color = Some(color.into_reader());
        }
        self
    }

    /// Puts the bars, and the areas, on each other instead of side by side.
    pub fn stacked(mut self) -> Self {
        self.look.is_stacked = true;
        self
    }

    /// Draws a smooth line from value to value, which goes no higher and no lower than they are.
    pub fn smooth(mut self) -> Self {
        self.look.is_smooth = true;
        self
    }

    /// A line across the chart at a value that has a name, such as a goal or a mean.
    pub fn level<Kind>(mut self, name: impl Into<String>, value: impl IntoProp<f32, Kind>) -> Self {
        self.look.levels.push(Level {
            name: name.into(),
            value: value.into_reader(),
        });
        self
    }

    /// Writes the values in another way than as numbers: `.written_as(|value| money(value, "BRL"))`.
    pub fn written_as(mut self, write: impl Fn(f64) -> String + 'static) -> Self {
        self.look.write = Some(Box::new(write));
        self
    }

    /// Shows so many items at a time, the last ones first. A finger drags the others in and two of them zoom,
    /// and it reads where it is held or taps.
    pub fn visible(mut self, items: usize) -> Self {
        self.visible = Some(items);
        self
    }

    /// Tells a signal which of the items a finger reads, for the page to show it. The chart marks it, also
    /// if the app sets it, and shows no bubble.
    pub fn selected(mut self, item: Signal<Option<usize>>) -> Self {
        self.selected = Some(item);
        self
    }

    /// Names the chart for assistive technologies. Without it the names of what it shows are its name.
    pub fn label<Kind>(mut self, label: impl IntoText<Kind>) -> Self {
        self.label = Some(label.into_text_reader());
        self
    }

    /// Sets the height in points. Without this it is 220, and more for a user who has large letters.
    pub fn height(mut self, points: f32) -> Self {
        self.height = Some(points);
        self
    }
}

impl<T: 'static> From<Chart<T>> for Element {
    #[track_caller]
    fn from(chart: Chart<T>) -> Self {
        debug_assert!(
            !chart.values.is_empty(),
            "a `chart` shows nothing without a `line`, an `area` or `bars`"
        );
        let Chart {
            items,
            along,
            values,
            look,
            visible,
            selected,
            label,
            height,
        } = chart;
        let kinds: Vec<Kind> = look.kinds().collect();
        let is_stacked = look.is_stacked;
        let data = memo(move || {
            items.with(|items| {
                let spots = items.iter().map(&along).collect();
                let series = values.iter().map(|value| items.iter().map(value).collect());
                Rc::new(Data::new(spots, series.collect(), &kinds, is_stacked))
            })
        });
        let described = Described {
            data,
            look,
            visible,
            selected,
            label,
        };
        let of_letters =
            || HEIGHT + MORE_FOR_LETTERS_OF_TWICE_THE_SIZE * (text_scale() - 1.0).max(0.0);
        let height = move || height.unwrap_or_else(of_letters);
        view(described).height(height).shrink(0.0)
    }
}
