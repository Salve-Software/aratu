//! What moves and is cut together, and the layers of the scene each such part paints in.

use aratu_reactive::{Effect, Scope, Signal};
use aratu_scene::{LayerId, Placement, Rect, Scene, Transform};
use rustc_hash::FxHashMap;

use super::elastic::Elastic;
use super::ending::Lag;
use super::indicator::Indicator;
use super::light::Held;
use super::momentum::Momentum;
use super::pinned::Stick;
use super::regions::{Keyed, Region};
use super::rows::Rows;
use super::stretch::Stretch;
use super::{Host, light};
use crate::element::Axis;

/// What moves and is cut together: the screen, or the inside of one scroll element.
pub(super) struct Pane {
    pub(super) node: Option<usize>,
    pub(super) parent: usize,
    pub(super) layers: PaneLayers,
    pub(super) sealed: bool,
    pub(super) axis: Axis,
    pub(super) indicator: Option<Indicator>,
    pub(super) elastic: Option<Elastic>,
    pub(super) lag: Option<Lag>,
    pub(super) scrolled: f64,
    pub(super) extent: f64,
    pub(super) base: f64,
    pub(super) rows: Option<Box<Rows>>,
    pub(super) region: Option<Box<Region>>,
    pub(super) keyed: Option<Box<Keyed>>,
    pub(super) offset: [f32; 2],
    pub(super) opacity: f32,
    pub(super) fade: f32,
    pub(super) owner: Option<Scope>,
    pub(super) shift: [f32; 2],
    pub(super) clip: Option<Rect>,
    pub(super) stale: bool,
    pub(super) departing: bool,
    pub(super) momentum: Momentum,
    pub(super) released_at: Option<f64>,
    pub(super) position: Option<Signal<f64>>,
    pub(super) tie: Option<Effect>,
    pub(super) published: f64,
    overlay: Option<usize>,
    pub(super) turn: Option<Turn>,
    pub(super) stretch: Option<Box<Stretch>>,
    pub(super) transform: Transform,
    pub(super) culls: bool,
    pub(super) lit: Option<Rect>,
    pub(super) strays: [f32; 2],
    pub(super) holds: Vec<Held>,
    pub(super) grown: f32,
    pub(super) detail: f32,
    pub(super) paged: bool,
    pub(super) stick: Option<Stick>,
}

/// What an element's pane does by the element's box: grow and turn about it, and slide by it.
#[derive(Clone, Copy)]
pub(super) struct Turn {
    pub(super) node: usize,
    pub(super) scale: f32,
    pub(super) radians: f32,
    pub(super) slide: [f32; 2],
}

/// A pane's scene layers in paint order; the first is inline, as nearly every pane has one.
#[derive(Default)]
pub(super) struct PaneLayers {
    pub(super) first: Option<LayerId>,
    rest: Vec<LayerId>,
}

impl PaneLayers {
    pub(super) fn last(&self) -> Option<LayerId> {
        self.rest.last().copied().or(self.first)
    }

    fn push(&mut self, layer: LayerId) {
        match self.first {
            None => self.first = Some(layer),
            Some(_) => self.rest.push(layer),
        }
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = LayerId> + '_ {
        self.first.into_iter().chain(self.rest.iter().copied())
    }

    /// Takes every layer after the first.
    pub(super) fn take_rest(&mut self) -> Vec<LayerId> {
        std::mem::take(&mut self.rest)
    }
}

impl Pane {
    pub(super) fn placement(&self) -> Placement {
        Placement {
            offset: self.shift,
            stretch: [0.0, 0.0],
            transform: self.transform,
            opacity: self.fade,
            clip: self.clip,
        }
    }

    fn new(node: Option<usize>, parent: usize) -> Self {
        Self {
            node,
            parent,
            layers: PaneLayers::default(),
            sealed: false,
            axis: Axis::Vertical,
            indicator: None,
            elastic: None,
            lag: None,
            scrolled: 0.0,
            extent: 0.0,
            base: 0.0,
            rows: None,
            region: None,
            keyed: None,
            offset: [0.0, 0.0],
            opacity: 1.0,
            fade: 1.0,
            owner: None,
            shift: [0.0, 0.0],
            clip: None,
            stale: true,
            departing: false,
            momentum: Momentum::default(),
            released_at: None,
            position: None,
            tie: None,
            published: 0.0,
            overlay: None,
            turn: None,
            stretch: None,
            transform: Transform::IDENTITY,
            culls: false,
            lit: None,
            strays: [0.0, 0.0],
            holds: Vec::new(),
            grown: 1.0,
            detail: 1.0,
            paged: false,
            stick: None,
        }
    }
}

/// The panes, in the order they paint, and which one each node and layer is in.
#[derive(Default)]
pub(super) struct Panes {
    pub(super) all: Vec<Pane>,
    pub(super) free: Vec<usize>,
    pub(super) order: Vec<usize>,
    pub(super) measured: Vec<usize>,
    pub(super) of_node: Vec<Option<usize>>,
    pub(super) moved: Vec<Option<usize>>,
    pub(super) of_layer: FxHashMap<LayerId, usize>,
    pub(super) painted: Vec<u32>,
    pub(super) mounting: Option<Scope>,
}

impl std::ops::Index<usize> for Panes {
    type Output = Pane;

    fn index(&self, pane: usize) -> &Pane {
        &self.all[pane]
    }
}

impl std::ops::IndexMut<usize> for Panes {
    fn index_mut(&mut self, pane: usize) -> &mut Pane {
        &mut self.all[pane]
    }
}

impl Host {
    /// The layer that what paints next in `pane` goes into, until `leave_layer` is told that it left.
    pub(super) fn layer_in(&mut self, scene: &mut Scene, pane: usize) -> LayerId {
        let layer = match self.panes[pane].layers.last() {
            Some(layer) if !self.panes[pane].sealed => layer,
            _ => {
                let layer = scene.insert_layer(self.top_of(scene, pane));
                self.give_layer(layer, pane);
                let pane = &mut self.panes[pane];
                pane.sealed = false;
                pane.stale = true;
                layer
            }
        };
        self.panes.painted[layer.index()] += 1;
        layer
    }

    /// Gives a pane one more layer, with nothing painted in it yet.
    fn give_layer(&mut self, layer: LayerId, pane: usize) {
        let at = layer.index();
        if at >= self.panes.painted.len() {
            self.panes.painted.resize(at + 1, 0);
        }
        self.panes.painted[at] = 0;
        self.panes.of_layer.insert(layer, pane);
        self.panes[pane].layers.push(layer);
        self.due.scroll = true;
    }

    /// Notes that something painted in a layer left it. With nothing in it any more the layer goes,
    /// but for the first of its pane, or each pane between others would leave one behind.
    pub(super) fn leave_layer(&mut self, scene: &mut Scene, layer: LayerId) {
        let Some(painted) = self.panes.painted.get_mut(layer.index()) else {
            return;
        };
        *painted = painted.saturating_sub(1);
        if *painted > 0 {
            return;
        }
        let Some(pane) = self.panes.of_layer.get(&layer) else {
            return;
        };
        let Pane { layers, sealed, .. } = &mut self.panes.all[*pane];
        let Some(at) = layers.rest.iter().position(|one| *one == layer) else {
            return;
        };
        *sealed |= at + 1 == layers.rest.len();
        layers.rest.remove(at);
        self.panes.of_layer.remove(&layer);
        scene.remove_layer(layer);
    }

    /// The topmost layer a pane and the ones inside it paint in the flow with.
    pub(super) fn top_of(&self, scene: &Scene, pane: usize) -> Option<LayerId> {
        let overlay = self.panes[pane].overlay;
        let inside = |layer: &LayerId| {
            if self.panes[pane]
                .indicator
                .as_ref()
                .is_some_and(|thumb| thumb.layer == *layer)
            {
                return false;
            }
            let mut owner = self.panes.of_layer.get(layer).copied();
            while let Some(index) = owner {
                if index == pane {
                    return true;
                }
                if Some(index) == overlay {
                    return false;
                }
                owner = (index != 0).then(|| self.panes[index].parent);
            }
            false
        };
        scene.order().iter().rev().copied().find(inside)
    }

    /// The pane absolute elements in `pane` paint into, made on the first of them.
    pub(super) fn overlay_of(&mut self, scene: &mut Scene, pane: usize) -> usize {
        if let Some(overlay) = self.panes[pane].overlay {
            return overlay;
        }
        let sealed = self.panes[pane].sealed;
        let overlay = self.open_pane(scene, None, pane);
        self.panes[overlay].owner = self.panes[pane].owner;
        self.panes[pane].sealed = sealed;
        self.panes[pane].overlay = Some(overlay);
        overlay
    }

    /// A pane inside `parent`, above all that `parent` has painted and below what it paints next.
    pub(super) fn open_pane(
        &mut self,
        scene: &mut Scene,
        node: Option<usize>,
        parent: usize,
    ) -> usize {
        let below = match self.panes.all.is_empty() {
            true => None,
            false => self.top_of(scene, parent),
        };
        let mut pane = Pane::new(node, parent);
        let within = self.panes.all.get(parent).is_some_and(|outer| outer.culls);
        pane.culls = light::may_cull() && (node.is_some() || within);
        pane.owner = match self.panes.all.is_empty() {
            true => None,
            false => self.panes.mounting.or(self.panes[parent].owner),
        };
        let index = match self.panes.free.pop() {
            Some(index) => {
                self.panes[index] = pane;
                index
            }
            None => {
                self.panes.all.push(pane);
                self.panes.all.len() - 1
            }
        };
        if index != parent {
            self.panes[parent].sealed = true;
        }
        self.panes.order.push(index);
        let layer = scene.insert_layer(below);
        self.give_layer(layer, index);
        index
    }

    pub(super) fn set_offset(&mut self, pane: usize, by: [f32; 2]) {
        if self.panes[pane].offset != by {
            self.panes[pane].offset = by;
            self.due.scroll = true;
        }
    }

    pub(super) fn set_opacity(&mut self, pane: usize, opacity: f32) {
        if self.panes[pane].opacity != opacity {
            self.panes[pane].opacity = opacity;
            self.due.scroll = true;
        }
    }

    pub(super) fn set_scale(&mut self, pane: usize, by: f32) {
        if let Some(turn) = &mut self.panes[pane].turn
            && turn.scale != by
        {
            turn.scale = by;
            self.due.scroll = true;
        }
    }

    pub(super) fn set_rotation(&mut self, pane: usize, radians: f32) {
        if let Some(turn) = &mut self.panes[pane].turn
            && turn.radians != radians
        {
            turn.radians = radians;
            self.due.scroll = true;
        }
    }

    pub(super) fn set_slide(&mut self, pane: usize, by: [f32; 2]) {
        if let Some(turn) = &mut self.panes[pane].turn
            && turn.slide != by
        {
            turn.slide = by;
            self.due.scroll = true;
        }
    }

    /// Takes a pane's layers out of the scene and frees its slot.
    pub(super) fn close_pane(&mut self, scene: &mut Scene, pane: usize) {
        if let Some(overlay) = self.panes[pane].overlay.take() {
            self.close_pane(scene, overlay);
        }
        if let Some(thumb) = self.panes[pane].indicator.take() {
            self.panes.of_layer.remove(&thumb.layer);
            scene.remove_layer(thumb.layer);
        }
        let layers = std::mem::take(&mut self.panes[pane].layers);
        let stretch = self.panes[pane].stretch.take();
        let stretched = stretch.map(|stretch| stretch.layer);
        for layer in layers.iter().chain(stretched) {
            self.panes.of_layer.remove(&layer);
            scene.remove_layer(layer);
        }
        self.panes.order.retain(|listed| *listed != pane);
        self.motions.glides.retain(|glide| glide.pane != pane);
        self.panes.measured.retain(|listed| *listed != pane);
        self.panes[pane] = Pane::new(None, 0);
        if let Some(motion) = self.motions.by_pane.get_mut(pane) {
            *motion = None;
        }
        self.panes.free.push(pane);
        self.drop_drags_over(pane);
    }
}
