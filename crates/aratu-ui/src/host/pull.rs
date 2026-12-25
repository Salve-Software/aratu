//! How far a finger holds the content of a scroll element past its start.

use aratu_reactive::Signal;

use super::Host;
use super::elastic::compress;
use super::nodes::NodeRef;

pub(super) struct Pull {
    told: Signal<f32>,
    by: f64,
}

impl Pull {
    pub(super) fn new(told: Signal<f32>, before: Option<&Self>) -> Self {
        let by = before.map_or(0.0, |before| before.by);
        Self { told, by }
    }
}

impl Host {
    // Content with no elastic effect stays where it is while the finger goes on.
    pub(super) fn pull_by(&mut self, index: usize, by: f32) -> f32 {
        let pane = &mut self.panes[index];
        let Some(pull) = pane.pull.as_mut().filter(|_| pane.way.elastic.is_none()) else {
            return by;
        };
        let to = pane.way.scrolled - pull.by + f64::from(by);
        let start = pane.way.travel.least;
        pull.by = (start - to).max(0.0);
        (to.max(start) - pane.way.scrolled) as f32
    }

    pub(super) fn end_pull(&mut self, index: usize) {
        if let Some(pull) = &mut self.panes[index].pull {
            pull.by = 0.0;
        }
    }

    pub(super) fn pull_at_start(&self, target: NodeRef) -> Option<(Signal<f32>, f32)> {
        let index = self.scroller_of(target)?;
        let pane = &self.panes[index];
        let told = pane.pull.as_ref()?.told;
        let whole_view = f64::from(self.viewport_along(index, pane.way.axis));
        let can_pull = pane.way.scrolled <= pane.way.travel.least && told.is_alive();
        can_pull.then(|| (told, compress(whole_view, whole_view) as f32))
    }

    pub(super) fn changed_pulls(&self) -> Vec<(Signal<f32>, f32)> {
        let scrollers = self.panes.scrollers.iter();
        let pulls = scrollers.filter_map(|index| {
            let told = self.panes[*index].pull.as_ref()?.told;
            let distance = self.pulled_distance(*index);
            let is_new = told.is_alive() && told.get_untracked() != distance;
            is_new.then_some((told, distance))
        });
        pulls.collect()
    }

    fn pulled_distance(&self, index: usize) -> f32 {
        if !self.is_dragged(index) {
            return 0.0;
        }
        let pane = &self.panes[index];
        let distance = match (&pane.way.elastic, &pane.pull) {
            (Some(elastic), _) => (-elastic.offset()).max(0.0),
            (None, Some(pull)) => compress(
                pull.by,
                f64::from(self.viewport_along(index, pane.way.axis)),
            ),
            (None, None) => 0.0,
        };
        distance as f32
    }
}
