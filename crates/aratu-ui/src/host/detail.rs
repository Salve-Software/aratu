//! Draws images and text again at the size of a scaled element, once it is still.

use std::time::{Duration, Instant};

use aratu_scene::Scene;

use super::culling::CulledItem;
use super::{Host, with};
use crate::{animation, clock};

const SHARPEN_DELAY: Duration = Duration::from_millis(120);

fn detail_for(by: f32) -> f32 {
    if by > 1.01 {
        ((by.log2() * 2.0).ceil() / 2.0).exp2()
    } else {
        1.0
    }
}

impl Host {
    pub(super) fn note_scale(&mut self, index: usize) {
        let pane = &mut self.panes.all[index];
        let by = pane.transform.scale();
        if std::mem::replace(&mut pane.scale, by) != by && detail_for(by) != pane.detail {
            self.motions.sharpen_at = Some(clock::now() + SHARPEN_DELAY);
        }
    }

    pub(super) fn is_due_to_sharpen(&self, now: Instant) -> bool {
        let still = !animation::has_baked() && self.motions.glides.is_empty();
        still && self.motions.sharpen_at.is_some_and(|at| at <= now)
    }

    pub(super) fn sharpen(&mut self, scene: &mut Scene, scale: f32) {
        self.motions.sharpen_at = None;
        let mut changed = Vec::new();
        for &index in &self.panes.order {
            let pane = &mut self.panes.all[index];
            let detail = detail_for(pane.scale);
            if std::mem::replace(&mut pane.detail, detail) != detail {
                changed.push(index);
            }
        }
        if changed.is_empty() {
            return;
        }
        for node in 0..self.pictures.of_node.len() {
            let pane = self.pane_of_image(node);
            if pane.is_some_and(|pane| changed.contains(&pane)) {
                self.cull_item(scene, CulledItem::Image(node), scale);
            }
        }
        for label in 0..self.labels.all.len() {
            let place = self.labels.all[label]
                .as_ref()
                .and_then(|label| label.place);
            let label_pane = place.map(|place| place.pane);
            if label_pane.is_some_and(|pane| changed.contains(&pane)) {
                self.cull_item(scene, CulledItem::Text(label), scale);
            }
        }
    }
}

pub(crate) fn sharpen_due() -> Option<Instant> {
    let at = with(|host| host.motions.sharpen_at)?;
    Some(animation::next_wake().map_or(at, |until| at.max(until)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_goes_up_by_steps_that_reach_the_size_shown() {
        assert_eq!(detail_for(1.0), 1.0);
        assert_eq!(detail_for(0.5), 1.0);
        for by in [1.2_f32, 1.5, 2.0, 2.5, 3.9, 6.0] {
            let detail = detail_for(by);
            assert!(detail >= by && detail < by * 1.42, "{detail} for {by}");
        }
        assert_eq!(detail_for(2.2), detail_for(2.8));
    }
}
