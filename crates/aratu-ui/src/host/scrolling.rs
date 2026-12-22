//! How far each scroll element went, by a wheel, a finger, a throw or the app.

use aratu_layout::Axis;
use aratu_reactive::Signal;
use aratu_scene::Scene;

use super::baking::thaw;
use super::elastic::Elastic;
use super::panes::Pane;
use super::{Host, with};

impl Host {
    fn scroll(&mut self, pane: usize, by: f32) -> bool {
        let pane = &mut self.panes[pane];
        let scrolled = (pane.scrolled + f64::from(by)).clamp(0.0, pane.extent);
        let reset = pane.elastic.as_mut().is_some_and(Elastic::reset);
        let moved = reset || scrolled != pane.scrolled;
        pane.scrolled = scrolled;
        self.due.scroll |= moved;
        moved
    }

    pub(super) fn viewport_axis(&self, index: usize) -> f32 {
        let pane = &self.panes[index];
        pane.node.map_or(0.0, |node| {
            let frame = self.nodes.frames[node];
            pane.axis.component(frame.w, frame.h)
        })
    }

    pub(super) fn drag_by(&mut self, index: usize, by: f32) -> bool {
        if self.panes[index].elastic.is_none() {
            return self.scroll(index, by);
        }
        let viewport = self.viewport_axis(index);
        let pane = &mut self.panes[index];
        let elastic = pane.elastic.as_mut().expect("elastic scroll pane");
        let before = elastic.offset();
        let scrolled = elastic.drag(pane.scrolled, by, pane.extent, viewport);
        let moved = scrolled != pane.scrolled || elastic.offset() != before;
        pane.scrolled = scrolled;
        self.due.scroll |= moved;
        moved
    }

    /// Defer the upper bound until layout includes any count change from the same batch.
    pub(super) fn scroll_to(&mut self, pane: usize, to: f64) {
        let pane = &mut self.panes[pane];
        pane.published = to;
        if to == pane.scrolled {
            return;
        }
        pane.momentum.stop();
        if let Some(elastic) = &mut pane.elastic {
            elastic.reset();
        }
        pane.scrolled = to.max(0.0);
        self.due.scroll = true;
    }

    /// The panes whose position moved since their signal was last written.
    fn moved(&mut self) -> Vec<(Signal<f64>, f64)> {
        let glides = &self.motions.glides;
        let moved = |(index, pane): (usize, &mut Pane)| {
            let position = pane.position.filter(|_| pane.published != pane.scrolled)?;
            if glides.iter().any(|glide| glide.pane == index) {
                return None;
            }
            pane.published = pane.scrolled;
            Some((position, pane.scrolled))
        };
        let panes = self.panes.all.iter_mut().enumerate();
        panes.filter_map(moved).collect()
    }

    pub(super) fn release_edge(&mut self, index: usize, speed: f32) -> bool {
        if self.panes[index]
            .elastic
            .as_ref()
            .is_none_or(|elastic| elastic.offset() == 0.0)
        {
            return false;
        }
        let viewport = self.viewport_axis(index);
        self.panes[index]
            .elastic
            .as_mut()
            .is_some_and(|elastic| elastic.release(speed, viewport))
    }
}

/// Writes the signals of the panes that scrolled and of the focus, outside the host.
pub(super) fn publish() -> bool {
    let (moved, mut refocused) = with(|host| (host.moved(), host.refocused()));
    for (position, to) in &moved {
        position.set(*to);
    }
    refocused.retain(|(focused, is)| focused.is_alive() && focused.get_untracked() != *is);
    for (focused, is) in &refocused {
        focused.set(*is);
    }
    !(moved.is_empty() && refocused.is_empty())
}

pub(crate) fn scroll_at(scene: &Scene, x: f32, y: f32, dx: f32, dy: f32) -> bool {
    let axis = Axis::dominant(dx, dy);
    with(|host| {
        let pane = host.pane_at(scene, x, y);
        let Some(pane) = pane.and_then(|pane| host.along(pane, axis)) else {
            return false;
        };
        host.scroll(pane, axis.component(dx, dy))
    })
}

pub(crate) fn coast_at(dt: f32, now: f64) -> bool {
    with(|host| host.coast(dt, Some(now)))
}

/// Whether some scroll element is coasting that the scene was not told about.
pub(crate) fn is_coasting() -> bool {
    with(|host| host.is_coasting())
}

/// Throws the scroll element tied to `position`, at points a second, as a finger would.
pub fn fling(position: Signal<f64>, speed: f32) {
    thaw();
    with(|host| {
        let tied = |pane: &&mut Pane| pane.position == Some(position);
        if let Some(pane) = host.panes.all.iter_mut().find(tied) {
            pane.momentum.start(speed);
            pane.released_at = Some(f64::INFINITY);
        }
    });
}

/// RegionMoves what is coasting by `dt` seconds, whatever the time is.
pub(crate) fn coast_for(dt: f32) -> bool {
    with(|host| host.coast(dt, None))
}
