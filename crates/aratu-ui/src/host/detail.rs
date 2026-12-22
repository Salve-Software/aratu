//! Images and texts made finer for an element that came to rest grown, and as they were after.

use std::time::{Duration, Instant};

use aratu_scene::Scene;

use super::light::Thing;
use super::{Host, with};
use crate::{animation, clock};

/// How long an element stays as large as it is before its images are made for that size.
const STILL: Duration = Duration::from_millis(120);

/// How much finer than its box an image is made where it shows `by` times as large: a power of √2.
fn detail_for(by: f32) -> f32 {
    match by > 1.01 {
        true => ((by.log2() * 2.0).ceil() / 2.0).exp2(),
        false => 1.0,
    }
}

impl Host {
    /// Starts the wait anew when a pane grew or shrank past the detail its images have.
    pub(super) fn note_growth(&mut self, index: usize) {
        let pane = &mut self.panes.all[index];
        let by = pane.transform.scale();
        if std::mem::replace(&mut pane.grown, by) != by && detail_for(by) != pane.detail {
            self.motions.sharpen_at = Some(clock::now() + STILL);
        }
    }

    /// Whether the wait is over, with nothing on its way that the scene was told of.
    pub(super) fn is_due_to_sharpen(&self, now: Instant) -> bool {
        let still = !animation::is_baked() && self.motions.glides.is_empty();
        still && self.motions.sharpen_at.is_some_and(|at| at <= now)
    }

    /// Makes what each pane shows for the size it shows at, where that is not what it had.
    pub(super) fn sharpen(&mut self, scene: &mut Scene, scale: f32) {
        self.motions.sharpen_at = None;
        let mut changed = Vec::new();
        for &index in &self.panes.order {
            let pane = &mut self.panes.all[index];
            let detail = detail_for(pane.grown);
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
                self.light_thing(scene, Thing::Image(node), scale);
            }
        }
        for label in 0..self.labels.all.len() {
            let label_pane = self.labels.all[label].as_ref().and_then(|label| label.pane);
            if label_pane.is_some_and(|pane| changed.contains(&pane)) {
                self.light_thing(scene, Thing::Text(label), scale);
            }
        }
    }
}

/// When the images of an element that came to rest grown, or back, are made for its size.
pub(crate) fn sharpen_due() -> Option<Instant> {
    let at = with(|host| host.motions.sharpen_at)?;
    Some(animation::baked_until().map_or(at, |until| at.max(until)))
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
