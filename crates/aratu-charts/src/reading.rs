//! What is read of a chart, with a mark at its place.

use std::rc::Rc;

use aratu_components::theme;
use aratu_ui::{Element, HitTest, Memo, Rect, Signal, column, memo, row, show, signal, untrack};

use crate::bubble::bubble;
use crate::look::{Kind, Look};
use crate::plan::{Plan, Shared};
use crate::scales::Scales;
use crate::sight::Stage;

const DOT: f32 = 12.0;
const NARROWEST_PLACE: f32 = 2.0;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mark {
    pub(crate) row: usize,
    pub(crate) x: f32,
    pub(crate) half_of_a_bar: f32,
    pub(crate) tops: Vec<Option<f32>>,
    pub(crate) plot: Rect,
    pub(crate) whole_width: f32,
}

#[derive(Clone)]
pub(crate) struct Reading {
    pub(crate) look: Rc<Look>,
    pub(crate) row: Memo<Option<usize>>,
    pub(crate) mark: Memo<Option<Mark>>,
    pub(crate) finger: Signal<Option<[f32; 2]>>,
    item: Signal<Option<usize>>,
    stage: Stage,
}

impl Mark {
    fn new(plan: &Plan, scales: &Scales, row: usize) -> Option<Self> {
        let (x, plot) = (scales.x(plan.data.at[row]), scales.plot);
        let is_seen = x >= plot.x - 1.0 && x <= plot.x + plot.w + 1.0;
        let tops = plan.data.series.iter().map(|values| {
            let top = values.top(row);
            (!top.is_nan()).then(|| scales.y(top))
        });
        let place = plan.data.band.map_or(0.0, |band| scales.width_of(band));
        is_seen.then(|| Self {
            row,
            x,
            half_of_a_bar: place.max(NARROWEST_PLACE) / 2.0,
            tops: tops.collect(),
            plot,
            whole_width: plan.layout.width,
        })
    }
}

impl Reading {
    pub(crate) fn new(stage: Stage, look: &Rc<Look>, item: Signal<Option<usize>>) -> Self {
        let row = memo(move || {
            let item = item.get()?;
            stage.plan.with(|Shared(plan)| plan.data.row_of(item))
        });
        let mark = memo(move || {
            let row = row.get()?;
            stage.with(|plan, scales| Mark::new(plan, scales, row))
        });
        Self {
            look: Rc::clone(look),
            row,
            mark,
            finger: signal(None),
            item,
            stage,
        }
    }

    pub(crate) fn goes_on(&self) -> bool {
        self.stage.sight.is_some()
    }

    pub(crate) fn with_plan<R>(&self, f: impl FnOnce(&Plan) -> R) -> R {
        self.stage.plan.with(|Shared(plan)| f(plan))
    }

    pub(crate) fn x_of_mark(&self) -> Option<f32> {
        let x = |mark: &Option<Mark>| mark.as_ref().map(|mark| mark.x);
        self.mark.with_untracked(x)
    }

    pub(crate) fn read(&self, row: Option<usize>) {
        let first_item = |row| untrack(|| self.with_plan(|plan| plan.data.first_item_of(row)));
        let item = row.map(first_item);
        if self.item.get_untracked() != item {
            self.item.set(item);
        }
    }

    // Returns whether that is another one than before.
    pub(crate) fn read_nearest_to(&self, x: f32) -> bool {
        let nearest = |plan: &Plan, scales: &Scales| plan.data.nearest_to(scales.place_at(x));
        let row = untrack(|| self.stage.with(nearest));
        let is_another = row.is_some() && row != self.row.get_untracked();
        if is_another {
            self.read(row);
        }
        is_another
    }

    pub(crate) fn step(&self, is_up: bool) {
        let count = untrack(|| self.with_plan(|plan| plan.data.len()));
        let next = match (self.row.get_untracked(), is_up) {
            (None, true) => Some(0),
            (None, false) => count.checked_sub(1),
            (Some(row), true) => Some(row + 1),
            (Some(row), false) => row.checked_sub(1),
        };
        let Some(next) = next.filter(|next| *next < count) else {
            return;
        };
        if let Some(sight) = self.stage.sight {
            let go = |plan: &Plan| sight.go_to_what_is_not_seen(plan, plan.data.at[next]);
            untrack(|| self.with_plan(go));
        }
        self.read(Some(next));
    }

    fn of_mark<R: Default + 'static>(
        &self,
        read: impl Fn(&Mark) -> R + 'static,
    ) -> impl Fn() -> R + 'static {
        let mark = self.mark;
        move || mark.with(|mark| mark.as_ref().map(&read).unwrap_or_default())
    }

    fn while_it_reads(&self, build: impl Fn(&Self) -> Element + 'static) -> Element {
        let (reading, mark) = (self.clone(), self.mark);
        let is_there = move || mark.with(Option::is_some);
        show(is_there, move || build(&reading))
    }

    pub(crate) fn place_behind_the_bars(&self) -> Option<Element> {
        let place = |reading: &Self| {
            row()
                .absolute()
                .left(0.0)
                .top(0.0)
                .width(reading.of_mark(|mark| 2.0 * mark.half_of_a_bar))
                .height(reading.of_mark(|mark| mark.plot.h))
                .radius(4.0)
                .background(|| theme::text().with_opacity(0.1))
                .offset(reading.of_mark(|mark| [mark.x - mark.half_of_a_bar, mark.plot.y]))
        };
        self.look
            .has(Kind::Bars)
            .then(|| self.while_it_reads(place))
    }

    pub(crate) fn marks_and_bubble(&self, has_bubble: bool) -> Element {
        self.while_it_reads(move |reading| {
            let kinds = reading.look.kinds().enumerate();
            let lines = kinds.filter(|(_, kind)| *kind != Kind::Bars);
            let dots: Vec<Element> = lines.map(|(series, _)| reading.dot(series)).collect();
            let hairline = (!dots.is_empty()).then(|| reading.hairline());
            column()
                .absolute()
                .inset(0.0)
                .hit_test(HitTest::Nothing)
                .children(hairline)
                .children(dots)
                .children(has_bubble.then(|| bubble(reading)))
        })
    }

    fn hairline(&self) -> Element {
        row()
            .absolute()
            .left(-0.5)
            .top(0.0)
            .width(1.0)
            .height(self.of_mark(|mark| mark.plot.h))
            .background(theme::muted_text)
            .offset(self.of_mark(|mark| [mark.x, mark.plot.y]))
    }

    fn dot(&self, series: usize) -> Element {
        let look = Rc::clone(&self.look);
        row()
            .absolute()
            .left(-DOT / 2.0)
            .top(-DOT / 2.0)
            .size(DOT, DOT)
            .radius(DOT / 2.0)
            .background(move || look.color(series))
            .border(2.0, theme::surface)
            .opacity(self.of_mark(move |mark| mark.tops[series].map_or(0.0, |_| 1.0)))
            .offset(self.of_mark(move |mark| [mark.x, mark.tops[series].unwrap_or_default()]))
    }
}
