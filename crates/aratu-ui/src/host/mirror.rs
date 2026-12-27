//! What runs from right to left. The layout, the app and its handlers count from where lines begin. The
//! screen counts from the left: what comes out of the layout is mirrored in its parent, and what a
//! finger does is mirrored back. Texts and boxes are made before it is known what they are in, and are
//! turned when they are placed. All of it is kept out of line, as an app that is not mirrored paid for
//! it otherwise: 3% of a frame that shows a new row.

use aratu_layout::Axis;
use aratu_scene::{QuadStyle, Radii, Rect, Scene};
use aratu_shell::Insets;

use super::Host;
use super::by_node::ByNode;
use super::panes::BoxTransform;

#[derive(Default)]
pub(super) struct Mirror {
    pub(super) is_any: bool,
    pub(super) was_any: bool,
    is_app: bool,
    own: ByNode<bool>,
    ran_both_ways: bool,
    pub(super) is_turned: bool,
}

impl Mirror {
    pub(super) fn set(&mut self, node: usize, is_mirrored: bool) {
        self.own.insert(node, is_mirrored);
        self.is_any |= is_mirrored;
        self.was_any |= is_mirrored;
        self.ran_both_ways |= is_mirrored != self.is_app;
    }

    pub(super) fn own(&self, node: usize) -> Option<bool> {
        self.own.get(node).copied()
    }

    fn any_own(&self) -> bool {
        self.own.iter().any(|(_, is_mirrored)| *is_mirrored)
    }

    pub(super) fn truncate(&mut self, nodes: usize) {
        self.own.truncate(nodes);
    }

    pub(super) fn take(&mut self, node: usize) -> Option<bool> {
        self.own.remove(node)
    }

    pub(super) fn forget(&mut self, node: usize) {
        if !self.own.is_empty() && self.take(node) == Some(true) {
            self.is_any = self.is_app || self.any_own();
        }
    }
}

impl BoxTransform {
    pub(super) fn mirrored(self) -> Self {
        Self {
            radians: -self.radians,
            slide: turned(self.slide),
            ..self
        }
    }
}

impl Host {
    pub(super) fn mirror_app(&mut self, is_mirrored: bool) {
        if self.mirror.is_app != is_mirrored {
            self.mirror.is_app = is_mirrored;
            self.mirror.was_any |= is_mirrored;
            self.mirror.ran_both_ways |= self.nodes.count > 1;
            self.turn_around();
        }
    }

    pub(super) fn is_app_mirrored(&self) -> bool {
        self.mirror.is_app
    }

    pub(super) fn turn_around(&mut self) {
        self.mirror.is_any = self.mirror.is_app || self.mirror.any_own();
        self.mirror.is_turned = true;
        self.pending.layout = true;
    }

    // It may have run the other way where it was, or while it was nowhere.
    pub(super) fn turn_what_comes_back(&mut self) {
        if self.mirror.ran_both_ways {
            self.turn_around();
        }
    }

    #[inline]
    pub(super) fn is_mirrored(&self, node: usize) -> bool {
        self.mirror.is_any && self.finds_mirror(node)
    }

    #[inline]
    pub(super) fn is_pane_mirrored(&self, pane: usize) -> bool {
        self.mirror.is_any && self.finds_mirror_of_pane(pane)
    }

    #[cold]
    fn finds_mirror_of_pane(&self, pane: usize) -> bool {
        let pane = &self.panes[pane];
        let node = pane.node.or(pane.carried);
        node.is_some_and(|node| self.finds_mirror(node))
    }

    pub(super) fn starts_at_right(&self, node: usize) -> bool {
        self.mirror.is_any && {
            let around = self.shown_in(node);
            around.is_some_and(|around| self.finds_mirror(around))
        }
    }

    // What leaves is no longer in what it was shown by, but runs as that does.
    fn shown_in(&self, node: usize) -> Option<usize> {
        let leaves = || self.exiting_origin(node).map(|(container, _)| container);
        self.nodes.tree.parent(node).or_else(leaves)
    }

    #[cold]
    #[inline(never)]
    fn finds_mirror(&self, node: usize) -> bool {
        if self.mirror.own.is_empty() {
            return self.mirror.is_app;
        }
        let mut around = std::iter::successors(Some(node), |node| self.shown_in(*node));
        let own = around.find_map(|node| self.mirror.own(node));
        own.unwrap_or(self.mirror.is_app)
    }

    pub(super) fn turned_in(&self, node: usize, way: [f32; 2]) -> [f32; 2] {
        if self.is_mirrored(node) {
            turned(way)
        } else {
            way
        }
    }

    pub(super) fn point_in(&self, node: usize, [x, y]: [f32; 2]) -> [f32; 2] {
        if self.is_mirrored(node) {
            [self.nodes.frames[node].w - x, y]
        } else {
            [x, y]
        }
    }

    pub(super) fn turned_along(&self, pane: usize, axis: Axis, by: f32) -> f32 {
        if axis == Axis::Horizontal && self.is_pane_mirrored(pane) {
            -by
        } else {
            by
        }
    }

    #[cold]
    #[inline(never)]
    pub(super) fn placed_in(&self, around: Option<usize>, part: Rect) -> Rect {
        match around.filter(|around| self.is_mirrored(*around)) {
            Some(around) => mirrored_in(self.nodes.frames[around], part),
            None => part,
        }
    }

    pub(super) fn radii_of(&self, node: usize) -> Radii {
        let radii = self.boxes.styles[node].radii();
        if self.is_mirrored(node) {
            radii.mirrored()
        } else {
            radii
        }
    }

    pub(super) fn look_of(&self, node: usize) -> QuadStyle {
        let style = self.boxes.styles[node];
        if self.is_mirrored(node) {
            style.mirrored()
        } else {
            style
        }
    }

    #[inline]
    pub(super) fn shown_style(&self, scene: &mut Scene, node: usize) -> QuadStyle {
        if self.is_mirrored(node) {
            self.turned_style(scene, node)
        } else {
            self.boxes.shown_style(scene, node)
        }
    }

    #[cold]
    fn turned_style(&self, scene: &mut Scene, node: usize) -> QuadStyle {
        let style = self.look_of(node);
        let ramp = self.boxes.ramp_of(node).filter(|_| style.is_ramp());
        ramp.map_or(style, |ramp| {
            let shown = scene.gradient_style(&ramp.mirrored());
            shown.with_radii(style.radii())
        })
    }

    #[cold]
    #[inline(never)]
    pub(super) fn turn_looks(&mut self, scene: &mut Scene, node: usize) {
        let is_mirrored = self.is_mirrored(node);
        let label = self.labels.of_node.get(node);
        let label = label.and_then(|label| self.labels.all[label].as_mut());
        if let Some((label, text)) = label.zip(self.labels.system.as_mut()) {
            text.mirror(&mut label.paragraph, is_mirrored);
        }
        let style = self.boxes.styles[node];
        if let Some((layer, quad)) = self.boxes.quads[node]
            && (style.is_ramp() || style.mirrored() != style)
        {
            let style = self.shown_style(scene, node);
            scene[layer].quads.set_style(quad, style);
        }
        if self.nodes.noted[node] {
            self.repaint_decoration(scene, node);
        }
    }

    pub(super) fn frame_for_app(&self, frame: Rect) -> Rect {
        if self.mirror.is_app {
            mirrored_in(Rect::new(0.0, 0.0, self.view.0, self.view.1), frame)
        } else {
            frame
        }
    }
}

pub(super) fn turned_insets(insets: Insets) -> Insets {
    Insets {
        left: insets.right,
        right: insets.left,
        ..insets
    }
}

pub(super) fn turned([x, y]: [f32; 2]) -> [f32; 2] {
    [-x, y]
}

pub(super) fn mirrored_in(around: Rect, part: Rect) -> Rect {
    let from_right = around.x + around.w - part.x - part.w;
    part.at(around.x + from_right, part.y)
}
