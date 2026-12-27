//! The boxes of elements whose size is animated, and an image that has room around it in one, which
//! is as large as what shows of the box lets it be.

use aratu_scene::{Clip, LayerId, Placement, Rect, Scene};

use super::Host;
use super::flush::{intersection, snap};
use super::panes::Pane;

pub(super) struct BoxStretch {
    node: usize,
    pub(super) layer: LayerId,
    by: [f32; 2],
    drawn: [f32; 2],
    grows_left: bool,
    clip: Option<Clip>,
    picture: Option<PictureStretch>,
}

impl BoxStretch {
    fn left(&self) -> f32 {
        if self.grows_left { -self.drawn[0] } else { 0.0 }
    }

    fn drawn_for(&self, frame: Rect) -> Rect {
        let [wider, taller] = self.drawn;
        Rect {
            x: frame.x + self.left(),
            w: (frame.w + wider).max(0.0),
            h: (frame.h + taller).max(0.0),
            ..frame
        }
    }
}

#[derive(Clone, Copy)]
struct PictureStretch {
    layer: LayerId,
    shift: [f32; 2],
    by: [f32; 2],
}

impl Pane {
    pub(super) fn stretched_layers(&self) -> [Option<LayerId>; 2] {
        let stretch = self.stretch.as_ref();
        let picture = stretch.and_then(|stretch| stretch.picture);
        [
            stretch.map(|stretch| stretch.layer),
            picture.map(|picture| picture.layer),
        ]
    }

    pub(super) fn stretched_placements(
        &self,
        corner: [f32; 2],
    ) -> [Option<(LayerId, Placement)>; 2] {
        let Some(stretch) = &self.stretch else {
            return [None, None];
        };
        let around = self.placement(corner);
        let [x, y] = around.offset;
        let place = Placement {
            offset: [x + stretch.left(), y],
            stretch: stretch.drawn,
            clip: stretch.clip,
            ..around
        };
        let of_picture = stretch.picture.map(|picture| {
            let [across, down] = picture.shift;
            let place = Placement {
                offset: [x + across, y + down],
                stretch: picture.by,
                ..place
            };
            (picture.layer, place)
        });
        [Some((stretch.layer, place)), of_picture]
    }

    pub(super) fn layer_placements(
        &self,
        corner: [f32; 2],
    ) -> impl Iterator<Item = (LayerId, Placement)> + '_ {
        let place = self.placement(corner);
        let rest = self.layers.iter().map(move |layer| (layer, place));
        let stretched = self.stretched_placements(corner);
        stretched.into_iter().flatten().chain(rest)
    }
}

impl Host {
    pub(super) fn has_box(&self, node: usize) -> bool {
        self.boxes.quads[node].is_some()
            || self.pictures.of_node.get(node).is_some()
            || self.boxes.decorations.holds(node)
            || self.nodes.tree.children(node).next().is_some()
    }

    pub(super) fn stretched_layer_of(&self, node: usize) -> Option<LayerId> {
        let [of_box, _] = self.panes[self.panes.moved.get(node)?].stretched_layers();
        of_box
    }

    pub(super) fn set_layout_shift(&mut self, index: usize, [x, y, w, h]: [f32; 4]) {
        let pane = &mut self.panes[index];
        let shifted = std::mem::replace(&mut pane.layout_shift, [x, y]) != [x, y];
        let stretched = (pane.stretch.as_mut())
            .is_some_and(|stretch| std::mem::replace(&mut stretch.by, [w, h]) != [w, h]);
        self.place_again_if(index, shifted || stretched);
    }

    pub(super) fn set_closed(&mut self, pane: usize, part: f32) {
        let before = std::mem::replace(&mut self.panes[pane].closed, part);
        self.place_again_if(pane, before != part);
    }

    pub(super) fn separate_what_closes(&mut self, scene: &mut Scene, pane: usize) {
        let pane = &self.panes[pane];
        let node = pane.carried.filter(|_| pane.closed != 0.0);
        if let Some(node) = node.filter(|_| pane.stretch.is_none()) {
            self.separate_box(scene, node);
        }
    }

    pub(super) fn separate_box(&mut self, scene: &mut Scene, node: usize) {
        let Some(own) = self.panes.moved.get(node) else {
            return;
        };
        if self.panes[own].stretch.is_some() {
            return self.separate_picture(scene, node);
        }
        let lowest = self.lowest_layer(scene, own);
        let layer = scene.insert_layer_under(lowest);
        self.give_layer(layer, own);
        self.move_box(scene, node, layer);
        self.move_picture(scene, node, layer);
        self.panes[own].stretch = Some(Box::new(BoxStretch {
            node,
            layer,
            by: [0.0, 0.0],
            drawn: [0.0, 0.0],
            grows_left: false,
            clip: None,
            picture: None,
        }));
        self.place_again(own);
        self.separate_picture(scene, node);
    }

    pub(super) fn separate_picture(&mut self, scene: &mut Scene, node: usize) {
        let Some(own) = self.panes.moved.get(node) else {
            return;
        };
        let [Some(of_box), None] = self.panes[own].stretched_layers() else {
            return;
        };
        if !self.is_apart_from_its_box(node) {
            return;
        }
        let layer = scene.insert_layer(Some(of_box));
        self.give_layer(layer, own);
        self.move_picture(scene, node, layer);
        if let Some(stretch) = &mut self.panes[own].stretch {
            stretch.picture = Some(PictureStretch {
                layer,
                shift: [0.0, 0.0],
                by: stretch.drawn,
            });
        }
        self.place_again(own);
    }

    pub(super) fn stretched_box(&self, node: usize, scale: f32) -> Rect {
        let own = self
            .panes
            .moved
            .get(node)
            .and_then(|own| self.panes[own].stretch.as_ref());
        let frame = snap(self.painted_frame(node), scale);
        own.map_or(frame, |stretch| stretch.drawn_for(frame))
    }

    fn fitted_picture(&self, node: usize, drawn: Rect, scale: f32) -> ([f32; 2], [f32; 2]) {
        let frame = snap(self.painted_frame(node), scale);
        let is_apart = self.is_apart_from_its_box(node);
        let place = |frame: Rect| self.picture_in(node, frame).filter(|_| is_apart);
        let Some((rest, now)) = place(frame).zip(place(drawn)) else {
            return (
                [drawn.x - frame.x, 0.0],
                [drawn.w - frame.w, drawn.h - frame.h],
            );
        };
        (
            [now.x - rest.x, now.y - rest.y],
            [now.w - rest.w, now.h - rest.h],
        )
    }

    pub(super) fn resolve_stretch(
        &mut self,
        index: usize,
        flown: [f32; 2],
        scale: f32,
        at_rest: bool,
    ) {
        let node = self.panes[index].stretch.as_ref();
        let Some(node) = node.map(|stretch| stretch.node) else {
            return;
        };
        let grows_left = self.starts_at_right(node);
        let pane = &mut self.panes[index];
        let Some(stretch) = &mut pane.stretch else {
            return;
        };
        let gone = self.nodes.frames[node].h * pane.closed;
        let [wider, taller] = [stretch.by[0] + flown[0], stretch.by[1] + flown[1] - gone];
        let edge = |by: f32| {
            if at_rest {
                (by * scale).round() / scale
            } else {
                by
            }
        };
        (stretch.drawn, stretch.grows_left) = ([wider, taller].map(edge), grows_left);
        let (has_picture, drawn) = (stretch.picture.is_some(), self.stretched_box(node, scale));
        if has_picture {
            let (shift, by) = self.fitted_picture(node, drawn, scale);
            let stretch = self.panes[index].stretch.as_mut();
            if let Some(picture) = stretch.and_then(|stretch| stretch.picture.as_mut()) {
                (picture.shift, picture.by) = (shift.map(edge), by.map(edge));
            }
        }
        let ends = self.to_window_rect(index, drawn);
        let (width, height, _) = self.view;
        let pane = &mut self.panes[index];
        let whole = pane.place.clip;
        let around = whole.map_or(Rect::new(0.0, 0.0, width, height), |clip| clip.rect);
        let mut cut = intersection(around, ends);
        if wider == 0.0 {
            (cut.x, cut.w) = (around.x, around.w);
        }
        if taller == 0.0 {
            (cut.y, cut.h) = (around.y, around.h);
        }
        let cut = Clip::from(cut);
        pane.place.clip = Some(whole.map_or(cut, |whole| cut.within(&whole)));
        if let Some(stretch) = &mut pane.stretch {
            stretch.clip = whole;
        }
    }
}
