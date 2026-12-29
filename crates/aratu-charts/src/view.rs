//! The element of a chart: its canvas, and what is over it while it is read.

use std::rc::Rc;

use aratu_ui::canvas::{canvas, measure_text};
use aratu_ui::{
    Curve, Element, Memo, Signal, column, effect, is_right_to_left, memo, prefers_reduced_motion,
    signal, untrack,
};

use crate::data::Data;
use crate::draw::{Drawing, LETTERS};
use crate::hand::read_by_hand;
use crate::layout::{Asked, Layout};
use crate::look::{Kind, Look};
use crate::plan::{Plan, Shared};
use crate::reading::Reading;
use crate::said;
use crate::sight::{Sight, Stage};
use crate::way::Way;

const LINES_COME_IN: (f32, Curve) = (0.7, Curve::EASE_IN_OUT);
const BARS_GROW_IN: (f32, Curve) = (0.45, Curve::EASE_OUT);
const VALUES_GO_IN: (f32, Curve) = (0.35, Curve::EASE_IN_OUT);

pub(crate) struct Described {
    pub(crate) data: Memo<Rc<Data>>,
    pub(crate) look: Look,
    pub(crate) visible: Option<usize>,
    pub(crate) selected: Option<Signal<Option<usize>>>,
    pub(crate) label: Option<Box<dyn Fn() -> String>>,
}

fn measure(text: &str, widest: Option<f32>) -> [f32; 2] {
    let style = widest.map_or(LETTERS, |widest| LETTERS.max_width(widest));
    measure_text(text, style)
}

fn plan_of(
    data: Memo<Rc<Data>>,
    look: &Rc<Look>,
    (size, sight): (Signal<[f32; 2]>, Option<Sight>),
    way: &Way,
) -> Memo<Shared> {
    let (look, way) = (Rc::clone(look), way.clone());
    let kinds: Vec<Kind> = look.kinds().collect();
    let mut last: Option<Rc<Plan>> = None;
    memo(move || {
        let (data, size) = (data.get(), size.get());
        let levels = look.levels.iter().map(|level| (level.value)().into());
        let levels: Vec<f64> = levels.collect();
        let layout = Layout::new(&Asked {
            size,
            is_mirrored: is_right_to_left(),
            data: &data,
            look: &look,
            levels: &levels,
            length_in_sight: sight.map(|sight| sight.length_in(&data)),
            measure_in_lines_of: &measure,
        });
        let plan = Plan::new(data, levels, layout);
        if size[0] <= 0.0 {
            return Shared(Rc::new(plan));
        }
        let plan = Rc::new(if untrack(prefers_reduced_motion) {
            plan
        } else {
            let part_of = |last: &Plan| untrack(|| way.part_of(last.number_of_start()));
            plan.after(last.as_deref().map(|last| (last, part_of(last))), &kinds)
        });
        last = Some(Rc::clone(&plan));
        Shared(plan)
    })
}

fn move_with(plan: Memo<Shared>, way: Way, has_bars: bool) {
    effect(move || {
        let Shared(plan) = plan.get();
        let pace = match (plan.comes_from_nothing(), has_bars) {
            (true, false) => LINES_COME_IN,
            (true, true) => BARS_GROW_IN,
            (false, _) => VALUES_GO_IN,
        };
        way.begin(plan.number_of_start(), pace);
    });
}

pub(crate) fn view(described: Described) -> Element {
    let Described {
        data,
        look,
        visible,
        selected,
        label,
    } = described;
    let (look, size, way) = (Rc::new(look), signal([0.0; 2]), Way::new());
    let sight = visible.map(Sight::new);
    let plan = plan_of(data, &look, (size, sight), &way);
    move_with(plan, way.clone(), look.has(Kind::Bars));

    let drawn = Rc::clone(&look);
    let marks = canvas(move |canvas| {
        let Shared(plan) = plan.get();
        let part = way.part_of(plan.number_of_start());
        let reach = sight.map(|sight| sight.reach(&plan));
        Drawing::new(&plan, &drawn, part, reach).draw(canvas);
    });
    let item = selected.unwrap_or_else(|| signal(None));
    let reading = Reading::new(Stage { plan, sight }, &look, item);
    let chart = column()
        .left_to_right()
        .children(reading.place_behind_the_bars())
        .child(marks.absolute().inset(0.0).measure(size))
        .children(sight.map(|sight| sight.scroller(plan)))
        .child(reading.marks_and_bubble(selected.is_none()));
    let chart = match sight {
        Some(sight) => sight.zoomed_by_hand(chart, plan),
        None => chart,
    };

    let names = look.series.iter().map(|series| series.name.as_str());
    let names = names.collect::<Vec<_>>().join(", ");
    let (row, stepped) = (reading.row, reading.clone());
    let value = move || {
        let row = row.get();
        data.with(|data| match row {
            Some(row) => said::one(&look, data, row),
            None => said::all(&look, data),
        })
    };
    read_by_hand(chart, &reading)
        .accessibility_label(label.unwrap_or_else(|| Box::new(move || names.clone())))
        .accessibility_value(value)
        .on_accessibility_step(move |is_up| stepped.step(is_up))
}
