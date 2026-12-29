//! What a chart shows now, and from where its values come if they have just changed.

use std::rc::Rc;

use crate::data::Data;
use crate::layout::Layout;
use crate::look::Kind;
use crate::scales::Scales;
use crate::shown::{Shown, Span};

// Of more than that nobody sees which one goes where.
const MOST_THAT_MOVE: usize = 2_000;

#[derive(Clone)]
pub(crate) struct Plan {
    pub(crate) data: Rc<Data>,
    pub(crate) levels: Vec<f64>,
    pub(crate) layout: Layout,
    start: Option<Rc<Start>>,
    number: usize,
}

#[derive(Clone)]
pub(crate) struct Shared(pub(crate) Rc<Plan>);

impl PartialEq for Shared {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

struct Start {
    scales: Option<Scales>,
    levels: Vec<f64>,
    spans: Option<Vec<Vec<Span>>>,
}

fn spans_of(
    data: &Data,
    kinds: &[Kind],
    from: impl Fn(usize, Kind, usize) -> Span,
) -> Option<Vec<Vec<Span>>> {
    let spans = |(series, kind): (usize, &Kind)| {
        (0..data.len())
            .map(|row| from(series, *kind, row))
            .collect()
    };
    (data.len() <= MOST_THAT_MOVE).then(|| kinds.iter().enumerate().map(spans).collect())
}

impl Start {
    // Bars grow from the ground, and lines come from one side.
    fn from_nothing(data: &Data, scales: &Scales, kinds: &[Kind]) -> Self {
        let ground = [scales.ground(); 2];
        let from = |series: usize, kind, row| match kind {
            Kind::Bars => ground,
            Kind::Line | Kind::Area => data.series[series].span(row),
        };
        Self {
            scales: None,
            levels: Vec::new(),
            spans: spans_of(data, kinds, from),
        }
    }

    fn from_what_is_shown(last: &Plan, part: f64, now: &Data, kinds: &[Kind]) -> Self {
        let shown = last.shown(part);
        let from = |series: usize, kind, row| {
            let to = now.series[series].span(row);
            let before = last.data.row_at_the_place_of(row, now);
            let before = before.map(|row| shown.span(series, row));
            let known = before.filter(|[_, top]| !top.is_nan());
            known.unwrap_or(if kind == Kind::Bars { [to[0]; 2] } else { to })
        };
        Self {
            scales: Some(shown.scales),
            spans: spans_of(now, kinds, from),
            levels: shown.levels,
        }
    }
}

impl Plan {
    pub(crate) fn new(data: Rc<Data>, levels: Vec<f64>, layout: Layout) -> Self {
        Self {
            data,
            levels,
            layout,
            start: None,
            number: 0,
        }
    }

    pub(crate) fn after(mut self, last: Option<(&Self, f64)>, kinds: &[Kind]) -> Self {
        self.number = last.map_or(1, |(last, _)| last.number + 1);
        if self.data.is_empty() {
            return self;
        }
        let Some((last, part)) = last.filter(|(last, _)| !last.data.is_empty()) else {
            let start = Start::from_nothing(&self.data, &self.layout.scales, kinds);
            self.start = Some(Rc::new(start));
            return self;
        };
        if last.data == self.data && last.levels == self.levels {
            (self.start, self.number) = (last.start.clone(), last.number);
        } else if last.data.has_the_unit_and_the_series_of(&self.data) {
            let start = Start::from_what_is_shown(last, part, &self.data, kinds);
            self.start = Some(Rc::new(start));
        }
        self
    }

    pub(crate) fn number_of_start(&self) -> Option<usize> {
        self.start.as_ref().map(|_| self.number)
    }

    pub(crate) fn comes_from_nothing(&self) -> bool {
        let start = self.start.as_ref();
        start.is_some_and(|start| start.scales.is_none())
    }

    pub(crate) fn shown(&self, part: f64) -> Shown<'_> {
        let rests = Shown {
            levels: self.levels.clone(),
            ..Shown::at_rest(&self.data, self.layout.scales)
        };
        let Some(start) = self.start.as_deref().filter(|_| part < 1.0) else {
            return rests;
        };
        let levels = self.levels.iter().enumerate().map(|(at, to)| {
            let from = start.levels.get(at).unwrap_or(to);
            from + (to - from) * part
        });
        let scales = start.scales.map(|from| from.on_the_way(rests.scales, part));
        Shown {
            levels: levels.collect(),
            from: start.spans.as_deref().map(|from| (from, part)),
            part_that_came: scales.is_none().then_some(part),
            scales: scales.unwrap_or(rests.scales),
            ..rests
        }
    }
}
