mod access;
mod elastic;
mod fields;
#[cfg(any(target_os = "android", test))]
mod fling;
mod indicator;
mod measure;
mod momentum;
mod pictures;

use elastic::Elastic;
use fields::{Edited, Field};
use indicator::Indicator;
use momentum::Momentum;
use pictures::Pictures;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

use aratu_reactive::{Scope, Signal, effect, scope, signal, unowned, untrack};
use aratu_scene::{
    Atlas, GlyphId, LayerId, PictureId, QuadId, QuadStyle, Rect, Rgba, Scene, SlotId, Store,
    Transform,
};
use aratu_shell::{Access, EditState, Insets, Key, Modifiers, TextInput, Waker};
use aratu_text::{Ink, Paragraph, TextStyle, TextSystem};
use taffy::prelude::{AvailableSpace, Display, Size, Style, TaffyAuto, TaffyTree, length};
use taffy::style::CompactLength;

use crate::element::{AccessSpec, Axis, Element, ImageSource, KeyedList, Prop, Restyle};
use crate::heights::Heights;

const ATLAS_SIZE: u32 = 1024;
/// Maximum combined string and glyph capacity kept by a vacant label slot.
const VACANT_LABEL_BYTES: usize = 4096;
/// How far a touch travels before it scrolls instead of tapping, in points.
const SLOP: f32 = 10.0;
/// How far back the speed of a release is measured, in seconds.
const TRAIL: f64 = 0.1;
/// The slowest release that leaves the content coasting, in points per second.
const FLING: f32 = 50.0;
/// Rows a list keeps mounted beyond the ones in its box, at each end.
const OVERSCAN: usize = 2;
/// How far a list scrolls from the origin of its rows before they are given a nearer one:
/// `f32` rectangles are exact to a 128th of a point up to here.
const REBASE: f64 = 65_536.0;

fn row_gap(style: &Style) -> f32 {
    let gap = style.gap.height.into_raw();
    if gap.tag() == CompactLength::LENGTH_TAG {
        gap.value().max(0.0)
    } else {
        0.0
    }
}

impl Axis {
    fn dominant(x: f32, y: f32) -> Self {
        if x.abs() > y.abs() {
            Self::Horizontal
        } else {
            Self::Vertical
        }
    }

    fn component(self, x: f32, y: f32) -> f32 {
        match self {
            Self::Horizontal => x,
            Self::Vertical => y,
        }
    }
}

type Tap = Box<dyn FnMut()>;
type Press = Box<dyn FnMut(bool)>;

/// A node and the generation of its slot, which changes when the node is removed: a pointer that
/// went down on an element reaches nothing else that takes its slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NodeRef {
    node: usize,
    generation: u32,
}

impl NodeRef {
    /// The node's slot and generation in one number, as assistive technologies identify it.
    pub(crate) fn id(self) -> u64 {
        u64::from(self.generation) << 32 | self.node as u64
    }

    pub(crate) fn from_id(id: u64) -> Self {
        Self {
            node: (id & u64::from(u32::MAX)) as usize,
            generation: (id >> 32) as u32,
        }
    }
}

/// The elements a pointer that is down will tap and shows pressed.
#[derive(Default)]
struct Pointer {
    tap: Option<NodeRef>,
    press: Option<NodeRef>,
}

enum Binding {
    Heights(usize, Box<dyn Fn() -> Heights>),
    Layout(usize, Restyle),
    Fill(usize, Box<dyn Fn() -> Rgba>),
    Ink(usize, Box<dyn Fn() -> Rgba>),
    Text(usize, Box<dyn Fn() -> String>),
    Image(usize, Box<dyn Fn() -> ImageSource>),
    Field(usize, Signal<String>),
    /// A pane and the signal its position is tied to.
    Position(usize, Signal<f64>),
    /// A region's pane and the condition its content is mounted on.
    Shown(usize, Box<dyn Fn() -> bool>),
    /// A keyed list's pane and what gives its children as they should be now.
    Each(usize, Box<dyn FnMut() -> KeyedList>),
    /// An element's own pane and how it moves, fades, grows and turns.
    Motion(usize, Motion),
}

/// The reactive offset, opacity, scale and rotation of one element, followed by one effect:
/// animations usually change several of them together.
#[derive(Default)]
struct Motion {
    offset: Option<Box<dyn Fn() -> [f32; 2]>>,
    opacity: Option<Box<dyn Fn() -> f32>>,
    scale: Option<Box<dyn Fn() -> f32>>,
    rotation: Option<Box<dyn Fn() -> f32>>,
}

impl Motion {
    fn is_empty(&self) -> bool {
        self.offset.is_none()
            && self.opacity.is_none()
            && self.scale.is_none()
            && self.rotation.is_none()
    }
}

/// The rows of a list. Only the ones near its box are mounted, and each shows whichever index
/// its signal holds.
struct Rows {
    heights: Heights,
    gap: f32,
    measured_width: Option<f32>,
    trim: bool,
    build: Rc<dyn Fn(Signal<usize>) -> Element>,
    /// The node the rows hang from, as tall as all of them together.
    spacer: usize,
    mounted: Vec<Row>,
    /// The indices the mounted rows cover.
    window: (usize, usize),
}

struct Row {
    height: Option<f32>,
    scope: Scope,
    node: usize,
    index: Signal<usize>,
    shows: usize,
}

/// What a list still needs for its rows to cover its box, to be done outside the host:
/// both run the app's code.
enum Wanted {
    /// A mounted row takes another index.
    Index(Signal<usize>, usize),
    /// A list needs one more row, built in the scope its pane lives in.
    Row {
        pane: usize,
        index: usize,
        build: Rc<dyn Fn(Signal<usize>) -> Element>,
        owner: Option<Scope>,
    },
    /// A region's content is to be built and mounted.
    Enter {
        pane: usize,
        build: Rc<dyn Fn() -> Element>,
        owner: Option<Scope>,
    },
    /// A region's content was unmounted; its scope is left to dispose.
    Leave(Scope),
    /// A keyed list has a new child to build and mount.
    Insert {
        pane: usize,
        id: u32,
        build: Box<dyn FnOnce() -> Element>,
        owner: Option<Scope>,
    },
    /// A keyed list's children are all mounted and can be put in order.
    Arrange(usize),
}

#[derive(Default)]
struct RowScratch {
    covered: Vec<bool>,
    free: Vec<usize>,
    placements: Vec<(usize, f32, Option<f32>)>,
    wanted: Vec<Wanted>,
}

/// The children an `each` keeps: by id, in the order they are in, and what is still to be done
/// to them.
struct Keyed {
    container: usize,
    /// The container's children that are not the list's; they stay first.
    fixed: Vec<usize>,
    mounted: HashMap<u32, (usize, Scope)>,
    wanted: Option<Vec<u32>>,
    builders: HashMap<u32, Box<dyn FnOnce() -> Element>>,
}

/// What a `show` holds: how to build its content, whether it should be mounted, and the node
/// and scope of what is.
struct Region {
    build: Rc<dyn Fn() -> Element>,
    wrapper: usize,
    wanted: bool,
    mounted: Option<(usize, Scope)>,
}

/// A block of text: the content, and the glyphs it put in the scene, relative to its corner.
struct Label {
    content: String,
    paragraph: Paragraph,
    glyphs: Vec<(GlyphId, Rect)>,
    pictures: Vec<(PictureId, Rect)>,
    shaped_for: Option<(f32, f32)>,
    origin: [f32; 2],
    stale: bool,
    layer: LayerId,
}

/// What moves and is cut together: the screen, or the inside of one scroll element.
struct Pane {
    /// The scroll element; the screen has none.
    node: Option<usize>,
    parent: usize,
    /// Its scene layers in paint order; a pane nested in it sits between two of them.
    layers: PaneLayers,
    /// A nested pane came after the last layer: what paints next needs a new one.
    sealed: bool,
    axis: Axis,
    indicator: Option<Indicator>,
    elastic: Option<Elastic>,
    scrolled: f64,
    /// Distance the content extends beyond the viewport on the scroll axis.
    extent: f64,
    /// The scroll position its layers' rectangles are relative to; only a list moves it.
    base: f64,
    rows: Option<Box<Rows>>,
    region: Option<Box<Region>>,
    keyed: Option<Box<Keyed>>,
    /// How far an `offset` moves the pane from where layout put it.
    offset: [f32; 2],
    /// How much of the pane shows by its own `opacity`, and with the panes it is in.
    opacity: f32,
    fade: f32,
    /// The reactive scope this pane was mounted in; the screen's has none.
    owner: Option<Scope>,
    /// Where its content sits on the screen, and the part of the screen it shows through.
    shift: [f32; 2],
    clip: Option<Rect>,
    stale: bool,
    momentum: Momentum,
    released_at: Option<f64>,
    /// The signal that follows `scrolled`, and the value it was last given.
    position: Option<Signal<f64>>,
    published: f64,
    overlay: Option<usize>,
    turn: Option<Turn>,
    transform: Transform,
}

/// The `scale` and `rotation` of the element a pane was opened for, about the element's center.
#[derive(Clone, Copy)]
struct Turn {
    node: usize,
    scale: f32,
    radians: f32,
}

/// A pane's scene layers in paint order. Nearly every pane has exactly one, kept inline so that
/// placing panes reads no other memory.
#[derive(Default)]
struct PaneLayers {
    first: Option<LayerId>,
    rest: Vec<LayerId>,
}

impl PaneLayers {
    fn last(&self) -> Option<LayerId> {
        self.rest.last().copied().or(self.first)
    }

    fn push(&mut self, layer: LayerId) {
        match self.first {
            None => self.first = Some(layer),
            Some(_) => self.rest.push(layer),
        }
    }

    fn iter(&self) -> impl Iterator<Item = LayerId> + '_ {
        self.first.into_iter().chain(self.rest.iter().copied())
    }

    /// Takes every layer after the first.
    fn take_rest(&mut self) -> Vec<LayerId> {
        std::mem::take(&mut self.rest)
    }
}

/// A touch that went down on a pane that can scroll.
struct Drag {
    pane: usize,
    start: [f32; 2],
    last: f32,
    scrolling: bool,
    /// When and where the touch was lately, to tell its speed at release.
    trail: Vec<(f64, [f32; 2])>,
}

impl Pane {
    fn new(node: Option<usize>, parent: usize) -> Self {
        Self {
            node,
            parent,
            layers: PaneLayers::default(),
            sealed: false,
            axis: Axis::Vertical,
            indicator: None,
            elastic: None,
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
            momentum: Momentum::default(),
            released_at: None,
            position: None,
            published: 0.0,
            overlay: None,
            turn: None,
            transform: Transform::IDENTITY,
        }
    }
}

/// The mounted screen: one column per property, indexed by node.
struct Host {
    tree: TaffyTree<usize>,
    layout_nodes: Vec<taffy::NodeId>,
    parents: Vec<Option<usize>>,
    first_child: Vec<Option<usize>>,
    next_sibling: Vec<Option<usize>>,
    /// Nodes `place` still has to look at; kept between calls for its allocation.
    pending: Vec<usize>,
    /// Each node's box on the screen, before rounding to the pixel.
    frames: Vec<Rect>,
    /// What a list adds to a row's place in its layout, to put it where its index is.
    lifts: Vec<f32>,
    /// Nodes with layout to redo, in themselves or in some descendant.
    touched: Vec<bool>,
    resized: Vec<bool>,
    styles: Vec<QuadStyle>,
    quads: Vec<Option<(LayerId, QuadId)>>,
    label_of: Vec<Option<usize>>,
    labels: Vec<Option<Label>>,
    picture_of: Vec<Option<usize>>,
    pictures: Pictures,
    reimaged: Vec<usize>,
    fields: HashMap<usize, Field>,
    access_specs: HashMap<usize, AccessSpec>,
    focused: Option<usize>,
    blink_from: Instant,
    fields_stale: bool,
    fields_revision: u64,
    emitted: Vec<(Rect, Ink)>,
    taps: HashMap<usize, Tap>,
    presses: HashMap<usize, Press>,
    generations: Vec<u32>,
    pointer: Pointer,
    by_quad: HashMap<(LayerId, QuadId), usize>,
    text: Option<TextSystem>,
    /// The screen first; a slot whose pane was removed is given out again.
    panes: Vec<Pane>,
    /// The panes in use, each after the one it is in.
    pane_order: Vec<usize>,
    measured_panes: Vec<usize>,
    row_scratch: RowScratch,
    pane_of_layer: HashMap<LayerId, usize>,
    free_nodes: Vec<usize>,
    free_labels: Vec<usize>,
    free_panes: Vec<usize>,
    /// A `show` changed its mind or an `each` its list: content to mount or unmount.
    regions_dirty: bool,
    /// The scope of the content being mounted now: the panes it opens belong to it.
    mounting: Option<Scope>,
    /// The pane a scroll element opens for its children.
    pane_of: Vec<Option<usize>>,
    /// The pane an element with an `offset` paints into, itself included.
    moved_of: Vec<Option<usize>>,
    scroll_dirty: bool,
    /// A row moved: nodes need placing though no layout changed.
    lifted: bool,
    drag: Option<Drag>,
    view: (f32, f32, f32),
    layout_dirty: bool,
    restyled: Vec<usize>,
    recolored: Vec<usize>,
}

impl Default for Host {
    fn default() -> Self {
        let mut tree = TaffyTree::new();
        tree.disable_rounding();
        Self {
            tree,
            layout_nodes: Vec::new(),
            parents: Vec::new(),
            first_child: Vec::new(),
            next_sibling: Vec::new(),
            pending: Vec::new(),
            frames: Vec::new(),
            lifts: Vec::new(),
            touched: Vec::new(),
            resized: Vec::new(),
            styles: Vec::new(),
            quads: Vec::new(),
            label_of: Vec::new(),
            labels: Vec::new(),
            picture_of: Vec::new(),
            pictures: Pictures::default(),
            reimaged: Vec::new(),
            fields: HashMap::new(),
            access_specs: HashMap::new(),
            focused: None,
            blink_from: Instant::now(),
            fields_stale: false,
            fields_revision: 0,
            emitted: Vec::new(),
            taps: HashMap::new(),
            presses: HashMap::new(),
            generations: Vec::new(),
            pointer: Pointer::default(),
            by_quad: HashMap::new(),
            text: None,
            panes: Vec::new(),
            pane_order: Vec::new(),
            measured_panes: Vec::new(),
            row_scratch: RowScratch::default(),
            pane_of_layer: HashMap::new(),
            free_nodes: Vec::new(),
            free_labels: Vec::new(),
            free_panes: Vec::new(),
            regions_dirty: false,
            mounting: None,
            pane_of: Vec::new(),
            moved_of: Vec::new(),
            scroll_dirty: false,
            lifted: false,
            drag: None,
            view: (0.0, 0.0, 0.0),
            layout_dirty: false,
            restyled: Vec::new(),
            recolored: Vec::new(),
        }
    }
}

thread_local! {
    static SAFE_AREA: Signal<Insets> = unowned(|| signal(Insets::default()));
    static HOST: RefCell<Host> = RefCell::new(Host::default());
}

fn with<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    HOST.with_borrow_mut(f)
}

impl Host {
    /// The layer that what paints next in `pane` goes into.
    fn layer_in(&mut self, scene: &mut Scene, pane: usize) -> LayerId {
        match self.panes[pane].layers.last() {
            Some(layer) if !self.panes[pane].sealed => layer,
            _ => {
                let layer = scene.insert_layer(self.top_of(scene, pane));
                self.pane_of_layer.insert(layer, pane);
                let pane = &mut self.panes[pane];
                pane.layers.push(layer);
                pane.sealed = false;
                pane.stale = true;
                self.scroll_dirty = true;
                layer
            }
        }
    }

    /// The topmost scene layer of a pane and of the panes inside it, below its overlay and its
    /// scroll indicator: what that pane paints in the flow goes above it.
    fn top_of(&self, scene: &Scene, pane: usize) -> Option<LayerId> {
        let overlay = self.panes[pane].overlay;
        let inside = |layer: &LayerId| {
            if self.panes[pane]
                .indicator
                .as_ref()
                .is_some_and(|thumb| thumb.layer == *layer)
            {
                return false;
            }
            let mut owner = self.pane_of_layer.get(layer).copied();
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
    fn overlay_of(&mut self, scene: &mut Scene, pane: usize) -> usize {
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

    /// A pane inside `parent`, with its first layer above everything `parent` has painted.
    /// What paints next in `parent` gets a new layer above this pane's.
    fn open_pane(&mut self, scene: &mut Scene, node: Option<usize>, parent: usize) -> usize {
        let below = match self.panes.is_empty() {
            true => None,
            false => self.top_of(scene, parent),
        };
        let mut pane = Pane::new(node, parent);
        pane.owner = match self.panes.is_empty() {
            true => None,
            false => self.mounting.or(self.panes[parent].owner),
        };
        let index = match self.free_panes.pop() {
            Some(index) => {
                self.panes[index] = pane;
                index
            }
            None => {
                self.panes.push(pane);
                self.panes.len() - 1
            }
        };
        if index != parent {
            self.panes[parent].sealed = true;
        }
        self.pane_order.push(index);
        let layer = scene.insert_layer(below);
        self.pane_of_layer.insert(layer, index);
        self.panes[index].layers.push(layer);
        self.scroll_dirty = true;
        index
    }

    /// A node with nothing in it yet, in a slot that is free or new.
    fn alloc(&mut self, parent: Option<usize>, style: QuadStyle) -> usize {
        if let Some(node) = self.free_nodes.pop() {
            self.parents[node] = parent;
            self.frames[node] = Rect::default();
            self.styles[node] = style;
            return node;
        }
        self.layout_nodes.push(taffy::NodeId::new(0));
        self.parents.push(parent);
        self.first_child.push(None);
        self.next_sibling.push(None);
        self.frames.push(Rect::default());
        self.lifts.push(0.0);
        self.touched.push(false);
        self.resized.push(false);
        self.styles.push(style);
        self.quads.push(None);
        self.label_of.push(None);
        self.picture_of.push(None);
        self.pane_of.push(None);
        self.moved_of.push(None);
        self.generations.push(0);
        self.layout_nodes.len() - 1
    }

    fn add(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        element: Element,
        parent: Option<usize>,
        bindings: &mut Vec<Binding>,
    ) -> usize {
        let fill = match &element.background {
            Some(Prop::Fixed(color)) => Some(*color),
            Some(Prop::Reactive(_)) => Some(Rgba::TRANSPARENT),
            None if element.on_tap.is_some()
                || element.on_press.is_some()
                || element.field.is_some() =>
            {
                Some(Rgba::TRANSPARENT)
            }
            None => None,
        };
        let style = QuadStyle::fill(fill.unwrap_or(Rgba::TRANSPARENT))
            .radius(element.radius)
            .border(element.border.0, element.border.1);
        let node = self.alloc(parent, style);
        let pane = match element.overlay {
            true => self.overlay_of(scene, pane),
            false => pane,
        };
        let turned = element.scale.is_some() || element.rotation.is_some();
        let pane = match turned || element.offset.is_some() || element.opacity.is_some() {
            false => pane,
            true => {
                let own = self.open_pane(scene, None, pane);
                self.moved_of[node] = Some(own);
                if turned {
                    self.panes[own].turn = Some(Turn {
                        node,
                        scale: 1.0,
                        radians: 0.0,
                    });
                }
                let mut motion = Motion::default();
                match element.offset {
                    Some(Prop::Fixed(by)) => self.panes[own].offset = by,
                    Some(Prop::Reactive(by)) => motion.offset = Some(by),
                    None => {}
                }
                match element.opacity {
                    Some(Prop::Fixed(opacity)) => self.panes[own].opacity = opacity,
                    Some(Prop::Reactive(opacity)) => motion.opacity = Some(opacity),
                    None => {}
                }
                match element.scale {
                    Some(Prop::Fixed(by)) => self.set_scale(own, by),
                    Some(Prop::Reactive(by)) => motion.scale = Some(by),
                    None => {}
                }
                match element.rotation {
                    Some(Prop::Fixed(radians)) => self.set_rotation(own, radians),
                    Some(Prop::Reactive(radians)) => motion.rotation = Some(radians),
                    None => {}
                }
                if !motion.is_empty() {
                    bindings.push(Binding::Motion(own, motion));
                }
                own
            }
        };
        if fill.is_some() {
            let layer = self.layer_in(scene, pane);
            let quad = (layer, scene[layer].quads.insert(Rect::default(), style));
            self.quads[node] = Some(quad);
            self.by_quad.insert(quad, node);
        }
        if let Some(tap) = element.on_tap {
            self.taps.insert(node, tap);
        }
        if let Some(press) = element.on_press {
            self.presses.insert(node, press);
        }
        if let Some(access) = element.access {
            self.access_specs.insert(node, access);
        }
        let editable = element.field.is_some();
        if let Some(spec) = element.field {
            let ink = match element.text.as_ref().map(|text| &text.color) {
                Some(Prop::Fixed(color)) => *color,
                _ => Rgba::BLACK,
            };
            bindings.push(Binding::Field(node, spec.value));
            self.add_field(scene, pane, node, spec, ink);
        }
        if let Some(spec) = element.picture {
            let source = match spec.source {
                Prop::Fixed(source) => source,
                Prop::Reactive(source) => {
                    let first = untrack(&source);
                    bindings.push(Binding::Image(node, source));
                    first
                }
            };
            self.add_picture(scene, pane, node, source, spec.fit, element.radius);
        }
        if let Some(Prop::Reactive(color)) = element.background {
            bindings.push(Binding::Fill(node, color));
        }
        for restyle in element.restyles {
            bindings.push(Binding::Layout(node, restyle));
        }

        let layout_node = match element.text {
            Some(spec) => {
                let content = match spec.content {
                    Prop::Fixed(content) => content,
                    Prop::Reactive(content) => {
                        bindings.push(Binding::Text(node, content));
                        String::new()
                    }
                };
                let color = match spec.color {
                    Prop::Fixed(color) => color,
                    Prop::Reactive(color) => {
                        bindings.push(Binding::Ink(node, color));
                        Rgba::TRANSPARENT
                    }
                };
                let style = TextStyle {
                    line_height: spec
                        .line_height
                        .unwrap_or_else(|| TextStyle::new(spec.size, color).line_height),
                    weight: spec.weight,
                    italic: spec.italic,
                    align: spec.align,
                    max_lines: spec.max_lines,
                    editable,
                    ..TextStyle::new(spec.size, color)
                };
                let layer = self.layer_in(scene, pane);
                let text = self.text.get_or_insert_with(text_system);
                let index = self.free_labels.pop().unwrap_or_else(|| {
                    self.labels.push(None);
                    self.labels.len() - 1
                });
                if let Some(label) = &mut self.labels[index] {
                    debug_assert!(label.glyphs.is_empty() && label.pictures.is_empty());
                    text.reset(&mut label.paragraph, &content, style);
                    label.content = content;
                    label.shaped_for = None;
                    label.origin = [0.0, 0.0];
                    label.stale = true;
                    label.layer = layer;
                } else {
                    self.labels[index] = Some(Label {
                        paragraph: text.paragraph(&content, style),
                        content,
                        glyphs: Vec::new(),
                        pictures: Vec::new(),
                        shaped_for: None,
                        origin: [0.0, 0.0],
                        stale: true,
                        layer,
                    });
                }
                self.label_of[node] = Some(index);
                if scene.atlas.is_empty() {
                    scene.atlas = Atlas::new(ATLAS_SIZE, ATLAS_SIZE);
                }
                self.tree.new_leaf_with_context(element.layout, node)
            }
            None => {
                let inside = match (element.scrolls, element.region) {
                    (None, None) if element.keyed.is_some() => self.open_pane(scene, None, pane),
                    (None, Some(region)) => {
                        let inside = self.open_pane(scene, None, pane);
                        self.pane_of[node] = Some(inside);
                        self.panes[inside].region = Some(Box::new(Region {
                            build: region.build,
                            wrapper: node,
                            wanted: false,
                            mounted: None,
                        }));
                        bindings.push(Binding::Shown(inside, region.when));
                        inside
                    }
                    (Some(axis), _) => {
                        let inside = self.open_pane(scene, Some(node), pane);
                        self.panes[inside].axis = axis;
                        self.panes[inside].elastic = element.elastic.then(Elastic::default);
                        self.pane_of[node] = Some(inside);
                        if let Some(position) = element.position {
                            self.panes[inside].position = Some(position);
                            bindings.push(Binding::Position(inside, position));
                        }
                        inside
                    }
                    (None, None) => pane,
                };
                let mut children = Vec::with_capacity(element.children.len());
                let mut previous = None;
                for child in element.children {
                    let index = self.add(scene, inside, child, Some(node), bindings);
                    children.push(self.layout_nodes[index]);
                    match previous {
                        Some(previous) => self.next_sibling[previous] = Some(index),
                        None => self.first_child[node] = Some(index),
                    }
                    previous = Some(index);
                }
                if let Some(rows) = element.rows {
                    let gap = row_gap(&element.layout);
                    let heights = match rows.heights {
                        Prop::Fixed(heights) => heights,
                        Prop::Reactive(read) => {
                            bindings.push(Binding::Heights(inside, read));
                            Heights::Variable(Vec::new())
                        }
                    };
                    if matches!(heights, Heights::Measured(_)) {
                        self.measured_panes.push(inside);
                    }
                    let height = heights.extent(gap) as f32;
                    let index = self.add_spacer(scene, inside, height, node, bindings);
                    children.push(self.layout_nodes[index]);
                    match previous {
                        Some(previous) => self.next_sibling[previous] = Some(index),
                        None => self.first_child[node] = Some(index),
                    }
                    self.panes[inside].rows = Some(Box::new(Rows {
                        heights,
                        gap,
                        measured_width: None,
                        trim: false,
                        build: rows.build,
                        spacer: index,
                        mounted: Vec::new(),
                        window: (0, 0),
                    }));
                }
                if element.scrolls.is_some()
                    && let Some(color) = element.indicator
                {
                    let layer = scene.insert_layer(self.top_of(scene, inside));
                    self.pane_of_layer.insert(layer, inside);
                    self.panes[inside].indicator = Some(Indicator::new(scene, layer, color));
                }
                if let Some(keyed) = element.keyed {
                    self.pane_of[node] = Some(inside);
                    let mut fixed = Vec::new();
                    let mut next = self.first_child[node];
                    while let Some(child) = next {
                        fixed.push(child);
                        next = self.next_sibling[child];
                    }
                    self.panes[inside].keyed = Some(Box::new(Keyed {
                        container: node,
                        fixed,
                        mounted: HashMap::new(),
                        wanted: None,
                        builders: HashMap::new(),
                    }));
                    bindings.push(Binding::Each(inside, keyed.list));
                }
                self.tree.new_with_children(element.layout, &children)
            }
        }
        .expect("taffy accepts any style and its own node ids");
        self.layout_nodes[node] = layout_node;
        node
    }

    /// The node a list's rows hang from: it takes the room of all of them, so the list scrolls
    /// as far as if they were mounted.
    fn add_spacer(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        height: f32,
        parent: usize,
        bindings: &mut Vec<Binding>,
    ) -> usize {
        let mut spacer = crate::element::column().height(height);
        spacer.layout.position = taffy::Position::Relative;
        self.add(scene, pane, spacer, Some(parent), bindings)
    }

    /// Mounts one more row of a list, showing `shows`.
    fn add_row(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        mut row: Element,
        index: Signal<usize>,
        shows: usize,
        scope: Scope,
    ) -> Vec<Binding> {
        let mut bindings = Vec::new();
        let Some(rows) = &self.panes[pane].rows else {
            return bindings;
        };
        let (spacer, last) = (rows.spacer, rows.mounted.last().map(|row| row.node));
        let lift = (rows.heights.offset(shows, rows.gap) - self.panes[pane].base) as f32;
        row.layout.position = taffy::Position::Absolute;
        row.layout.inset = taffy::Rect {
            left: length(0.0),
            right: length(0.0),
            top: length(0.0),
            bottom: TaffyAuto::AUTO,
        };
        let height = if matches!(rows.heights, Heights::Measured(_)) {
            if row.layout.size.height.into_raw().tag() == CompactLength::PERCENT_TAG {
                row.layout.size.height = TaffyAuto::AUTO;
            }
            None
        } else {
            let height = rows.heights.height(shows);
            row.layout.size.height = length(height);
            Some(height)
        };

        self.mounting = Some(scope);
        let node = self.add(scene, pane, row, Some(spacer), &mut bindings);
        self.mounting = None;
        let layout = self.layout_nodes[node];
        self.tree
            .add_child(self.layout_nodes[spacer], layout)
            .expect("both are nodes of this tree");
        match last {
            Some(last) => self.next_sibling[last] = Some(node),
            None => self.first_child[spacer] = Some(node),
        }
        self.lifts[node] = lift;
        self.layout_dirty = true;
        self.touch(node);
        if let Some(rows) = &mut self.panes[pane].rows {
            rows.mounted.push(Row {
                height,
                node,
                index,
                shows,
                scope,
            });
        }
        bindings
    }

    fn set_heights(&mut self, pane: usize, heights: Heights) {
        let Some(rows) = &mut self.panes[pane].rows else {
            return;
        };
        let count = heights.count();
        let old_count = rows.heights.count();
        if heights == rows.heights {
            return;
        }
        if let (Heights::Measured(live), Heights::Measured(_)) = (&mut rows.heights, &heights) {
            if count == old_count {
                return;
            }
            live.resize(count);
        } else {
            if matches!(heights, Heights::Measured(_)) {
                self.measured_panes.push(pane);
            }
            rows.heights = heights;
        }
        if count < old_count {
            rows.trim = true;
            self.regions_dirty = true;
        }
        self.resize_spacer(pane);
    }

    fn resize_spacer(&mut self, pane: usize) {
        let pane = &mut self.panes[pane];
        let Some(rows) = &mut pane.rows else {
            return;
        };
        pane.stale = true;
        self.scroll_dirty = true;
        rows.window = (0, 0);
        let spacer = rows.spacer;
        let height = rows.heights.extent(rows.gap) as f32;
        let mut style = self.layout_style(spacer);
        style.size.height = length(height);
        self.set_layout_style(spacer, style);
    }

    fn trim_rows(&mut self, scene: &mut Scene, pane: usize, wanted: &mut Vec<Wanted>) {
        let Some(rows) = &mut self.panes[pane].rows else {
            return;
        };
        rows.trim = false;
        let mut removed = Vec::new();
        rows.mounted.retain(|row| {
            if row.shows < rows.heights.count() {
                return true;
            }
            removed.push((row.node, row.scope));
            false
        });
        if removed.is_empty() {
            return;
        }
        rows.window = (0, 0);
        let mut next = None;
        for row in rows.mounted.iter().rev() {
            self.next_sibling[row.node] = next;
            next = Some(row.node);
        }
        self.first_child[rows.spacer] = next;
        for (node, scope) in removed {
            self.remove(scene, node);
            wanted.push(Wanted::Leave(scope));
        }
    }

    fn set_offset(&mut self, pane: usize, by: [f32; 2]) {
        if self.panes[pane].offset != by {
            self.panes[pane].offset = by;
            self.scroll_dirty = true;
        }
    }

    fn set_opacity(&mut self, pane: usize, opacity: f32) {
        if self.panes[pane].opacity != opacity {
            self.panes[pane].opacity = opacity;
            self.scroll_dirty = true;
        }
    }

    fn set_scale(&mut self, pane: usize, by: f32) {
        if let Some(turn) = &mut self.panes[pane].turn
            && turn.scale != by
        {
            turn.scale = by;
            self.scroll_dirty = true;
        }
    }

    fn set_rotation(&mut self, pane: usize, radians: f32) {
        if let Some(turn) = &mut self.panes[pane].turn
            && turn.radians != radians
        {
            turn.radians = radians;
            self.scroll_dirty = true;
        }
    }

    /// A `show` wants its content mounted or not.
    fn want(&mut self, pane: usize, wanted: bool) {
        if let Some(region) = &mut self.panes[pane].region
            && region.wanted != wanted
        {
            region.wanted = wanted;
            self.regions_dirty = true;
        }
    }

    /// Mounts a region's content, built in `scope`; `None` when it is no longer wanted.
    fn enter(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        content: Element,
        scope: Scope,
    ) -> Option<Vec<Binding>> {
        let region = self.panes[pane].region.as_mut()?;
        if !region.wanted || region.mounted.is_some() {
            return None;
        }
        let wrapper = region.wrapper;
        let mut bindings = Vec::new();
        self.mounting = Some(scope);
        let child = self.add(scene, pane, content, Some(wrapper), &mut bindings);
        self.mounting = None;
        if let Some(region) = &mut self.panes[pane].region {
            region.mounted = Some((child, scope));
        }
        self.first_child[wrapper] = Some(child);
        self.tree
            .add_child(self.layout_nodes[wrapper], self.layout_nodes[child])
            .expect("both are nodes of this tree");
        self.display(wrapper, Display::Flex);
        self.touch(child);
        Some(bindings)
    }

    /// Unmounts a region's content and gives back the scope it was built in.
    fn leave(&mut self, scene: &mut Scene, pane: usize) -> Option<Scope> {
        let region = self.panes[pane].region.as_mut()?;
        let (child, scope) = region.mounted.take()?;
        let wrapper = region.wrapper;
        self.remove(scene, child);
        self.first_child[wrapper] = None;
        self.display(wrapper, Display::None);
        self.touch(wrapper);
        for layer in self.panes[pane].layers.take_rest() {
            self.pane_of_layer.remove(&layer);
            scene.remove_layer(layer);
        }
        self.panes[pane].sealed = false;
        Some(scope)
    }

    /// An `each` has its list as it should be now.
    fn want_list(&mut self, pane: usize, list: KeyedList) {
        let Some(keyed) = &mut self.panes[pane].keyed else {
            return;
        };
        let mut wanted = Vec::with_capacity(list.len());
        for (id, build) in list {
            wanted.push(id);
            if let Some(build) = build {
                keyed.builders.insert(id, build);
            }
        }
        keyed.wanted = Some(wanted);
        self.regions_dirty = true;
    }

    /// Mounts a child of a keyed list, built in `scope`, as the container's last for now.
    fn insert(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        id: u32,
        child: Element,
        scope: Scope,
    ) -> Vec<Binding> {
        let mut bindings = Vec::new();
        let Some(container) = self.panes[pane].keyed.as_ref().map(|keyed| keyed.container) else {
            return bindings;
        };
        self.mounting = Some(scope);
        let node = self.add(scene, pane, child, Some(container), &mut bindings);
        self.mounting = None;
        self.tree
            .add_child(self.layout_nodes[container], self.layout_nodes[node])
            .expect("both are nodes of this tree");
        if let Some(keyed) = &mut self.panes[pane].keyed {
            keyed.mounted.insert(id, (node, scope));
        }
        self.touch(node);
        self.layout_dirty = true;
        bindings
    }

    /// Puts a keyed list's children in the order its list has them.
    fn arrange(&mut self, pane: usize) {
        let Some(keyed) = &mut self.panes[pane].keyed else {
            return;
        };
        let Some(wanted) = keyed.wanted.take() else {
            return;
        };
        let container = keyed.container;
        let listed = wanted.iter().filter_map(|id| keyed.mounted.get(id));
        let nodes: Vec<usize> = keyed
            .fixed
            .iter()
            .copied()
            .chain(listed.map(|(node, _)| *node))
            .collect();
        keyed.builders.clear();

        let layouts: Vec<taffy::NodeId> =
            nodes.iter().map(|node| self.layout_nodes[*node]).collect();
        self.tree
            .set_children(self.layout_nodes[container], &layouts)
            .expect("all are nodes of this tree");
        self.first_child[container] = nodes.first().copied();
        for (at, node) in nodes.iter().enumerate() {
            self.next_sibling[*node] = nodes.get(at + 1).copied();
        }
        self.touch(container);
        self.layout_dirty = true;
    }

    fn display(&mut self, node: usize, display: Display) {
        let mut style = self.layout_style(node);
        style.display = display;
        self.set_layout_style(node, style);
    }

    /// Takes a node and everything under it out of the layout, the scene and the host.
    fn remove(&mut self, scene: &mut Scene, root: usize) {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            let mut next = self.first_child[node].take();
            while let Some(child) = next {
                pending.push(child);
                next = self.next_sibling[child].take();
            }
            if let Some(pane) = self.pane_of[node].take() {
                self.close_pane(scene, pane);
            }
            if let Some(pane) = self.moved_of[node].take() {
                self.close_pane(scene, pane);
            }
            if let Some((layer, quad)) = self.quads[node].take() {
                scene[layer].quads.remove(quad);
                self.by_quad.remove(&(layer, quad));
            }
            self.remove_picture(scene, node);
            self.remove_field(scene, node);
            self.access_specs.remove(&node);
            if let Some(label) = self.label_of[node].take() {
                let label_ref = self.labels[label].as_mut().expect("mounted label");
                for (glyph, _) in label_ref.glyphs.drain(..) {
                    scene[label_ref.layer].glyphs.remove(glyph);
                }
                for (picture, _) in label_ref.pictures.drain(..) {
                    scene[label_ref.layer].pictures.remove(picture);
                }
                let bytes = label_ref.content.capacity()
                    + label_ref.glyphs.capacity() * size_of::<(GlyphId, Rect)>()
                    + label_ref.pictures.capacity() * size_of::<(PictureId, Rect)>();
                if bytes > VACANT_LABEL_BYTES {
                    self.labels[label] = None;
                }
                self.free_labels.push(label);
            }
            self.taps.remove(&node);
            self.presses.remove(&node);
            self.generations[node] = self.generations[node].wrapping_add(1);
            let _ = self.tree.remove(self.layout_nodes[node]);
            self.parents[node] = None;
            self.next_sibling[node] = None;
            self.lifts[node] = 0.0;
            self.touched[node] = false;
            self.resized[node] = false;
            self.free_nodes.push(node);
        }
        self.layout_dirty = true;
    }

    /// Takes a pane's layers out of the scene and frees its slot.
    fn close_pane(&mut self, scene: &mut Scene, pane: usize) {
        if let Some(overlay) = self.panes[pane].overlay.take() {
            self.close_pane(scene, overlay);
        }
        if let Some(thumb) = self.panes[pane].indicator.take() {
            self.pane_of_layer.remove(&thumb.layer);
            scene.remove_layer(thumb.layer);
        }
        let layers = std::mem::take(&mut self.panes[pane].layers);
        for layer in layers.iter() {
            self.pane_of_layer.remove(&layer);
            scene.remove_layer(layer);
        }
        self.pane_order.retain(|listed| *listed != pane);
        self.measured_panes.retain(|listed| *listed != pane);
        self.panes[pane] = Pane::new(None, 0);
        self.free_panes.push(pane);
        if self.drag.as_ref().is_some_and(|drag| drag.pane == pane) {
            self.drag = None;
        }
    }

    /// Unmounts the children of a keyed list whose keys left it, and asks for the ones whose
    /// keys are new and then for the order.
    fn settle_list(&mut self, scene: &mut Scene, pane: usize, wanted: &mut Vec<Wanted>) {
        let owner = self.panes[pane].owner;
        let Some(keyed) = &mut self.panes[pane].keyed else {
            return;
        };
        let Some(list) = &keyed.wanted else {
            return;
        };
        let kept: HashSet<u32> = list.iter().copied().collect();
        let gone: Vec<u32> = keyed
            .mounted
            .keys()
            .copied()
            .filter(|id| !kept.contains(id))
            .collect();
        let mut removed = Vec::with_capacity(gone.len());
        for id in gone {
            if let Some(child) = keyed.mounted.remove(&id) {
                removed.push(child);
            }
        }
        for id in list {
            if !keyed.mounted.contains_key(id)
                && let Some(build) = keyed.builders.remove(id)
            {
                wanted.push(Wanted::Insert {
                    pane,
                    id: *id,
                    build,
                    owner,
                });
            }
        }
        wanted.push(Wanted::Arrange(pane));
        for (node, scope) in removed {
            self.remove(scene, node);
            wanted.push(Wanted::Leave(scope));
        }
    }

    fn recycle(&mut self, scene: &mut Scene, wanted: &mut Vec<Wanted>) {
        if std::mem::take(&mut self.regions_dirty) {
            let shrinking: Vec<_> = self
                .pane_order
                .iter()
                .copied()
                .filter(|&pane| self.panes[pane].rows.as_ref().is_some_and(|rows| rows.trim))
                .collect();
            for pane in shrinking {
                self.trim_rows(scene, pane, wanted);
            }
            let mut leaving = Vec::new();
            for &index in &self.pane_order {
                let Some(region) = &self.panes[index].region else {
                    continue;
                };
                match (region.wanted, region.mounted) {
                    (true, None) => wanted.push(Wanted::Enter {
                        pane: index,
                        build: Rc::clone(&region.build),
                        owner: self.panes[index].owner,
                    }),
                    (false, Some(_)) => leaving.push(index),
                    _ => {}
                }
            }
            for pane in leaving {
                // An outer region that left took this one with it.
                if self.pane_order.contains(&pane)
                    && let Some(scope) = self.leave(scene, pane)
                {
                    wanted.push(Wanted::Leave(scope));
                }
            }
            let listed: Vec<usize> = self
                .pane_order
                .iter()
                .copied()
                .filter(|index| {
                    let keyed = &self.panes[*index].keyed;
                    keyed.as_ref().is_some_and(|keyed| keyed.wanted.is_some())
                })
                .collect();
            for pane in listed {
                self.settle_list(scene, pane, wanted);
            }
        }
        for at in 0..self.pane_order.len() {
            let index = self.pane_order[at];
            let Some(node) = self.panes[index].node else {
                continue;
            };
            let frame = self.frames[node];
            let pane = &mut self.panes[index];
            let Some(rows) = &mut pane.rows else {
                continue;
            };
            if frame.h <= 0.0 || rows.heights.count() == 0 {
                continue;
            }
            let top = pane.scrolled - f64::from(self.frames[rows.spacer].y - frame.y);
            let bottom = top + f64::from(frame.h);
            let (start, end) = rows.heights.visible(top, bottom, rows.gap);
            let last = end.saturating_add(OVERSCAN).min(rows.heights.count());
            let first = start.saturating_sub(OVERSCAN).min(last);
            let rebase = (pane.scrolled - pane.base).abs() > REBASE;
            if (first, last) == rows.window && !rebase {
                continue;
            }
            rows.window = (first, last);
            if rebase {
                pane.base = rows.heights.offset(first, rows.gap);
                self.scroll_dirty = true;
            }

            let inside = |shows: usize| (first..last).contains(&shows);
            let scratch = &mut self.row_scratch;
            scratch.covered.clear();
            scratch.covered.resize(last - first, false);
            scratch.free.clear();
            for (slot, row) in rows.mounted.iter().enumerate() {
                match inside(row.shows) {
                    true => scratch.covered[row.shows - first] = true,
                    false => scratch.free.push(slot),
                }
            }
            let measured = matches!(rows.heights, Heights::Measured(_));
            for shows in (first..last).filter(|shows| !scratch.covered[shows - first]) {
                match scratch.free.pop() {
                    Some(slot) => {
                        rows.mounted[slot].shows = shows;
                        wanted.push(Wanted::Index(rows.mounted[slot].index, shows));
                        self.layout_dirty |= measured;
                    }
                    None => wanted.push(Wanted::Row {
                        pane: index,
                        index: shows,
                        build: Rc::clone(&rows.build),
                        owner: pane.owner,
                    }),
                }
            }
            for row in &mut rows.mounted {
                let lift = (rows.heights.offset(row.shows, rows.gap) - pane.base) as f32;
                let resize = row.height.and_then(|before| {
                    let height = rows.heights.height(row.shows);
                    row.height = Some(height);
                    (height != before).then_some(height)
                });
                if self.lifts[row.node] != lift || resize.is_some() {
                    scratch.placements.push((row.node, lift, resize));
                }
            }
        }
        let mut placements = std::mem::take(&mut self.row_scratch.placements);
        for (node, lift, resize) in placements.drain(..) {
            if let Some(height) = resize {
                let mut style = self.layout_style(node);
                style.size.height = length(height);
                self.set_layout_style(node, style);
            }
            if self.lifts[node] != lift {
                self.lifts[node] = lift;
                self.touch(node);
                self.lifted = true;
            }
        }
        self.row_scratch.placements = placements;
    }

    fn touch(&mut self, mut node: usize) {
        while !self.touched[node] {
            self.touched[node] = true;
            match self.parents[node] {
                Some(parent) => node = parent,
                None => break,
            }
        }
    }

    fn layout_style(&self, node: usize) -> Style {
        self.tree
            .style(self.layout_nodes[node])
            .expect("every node was created in this tree")
            .clone()
    }

    fn set_layout_style(&mut self, node: usize, style: Style) {
        if self.layout_style(node) != style {
            if let Some(pane) = self.pane_of[node]
                && let Some(rows) = &mut self.panes[pane].rows
                && rows.gap != row_gap(&style)
            {
                rows.gap = row_gap(&style);
                self.resize_spacer(pane);
            }
            self.tree
                .set_style(self.layout_nodes[node], style)
                .expect("every node was created in this tree");
            self.layout_dirty = true;
            self.touch(node);
        }
    }

    fn set_ink(&mut self, node: usize, color: Rgba) {
        let Some(label) = self.label_of[node] else {
            return;
        };
        let paragraph = &mut self.labels[label]
            .as_mut()
            .expect("mounted label")
            .paragraph;
        if paragraph.color() != color {
            paragraph.set_color(color);
            self.recolored.push(label);
        }
    }

    fn set_fill(&mut self, node: usize, color: Rgba) {
        if self.styles[node].fill != color {
            self.styles[node].fill = color;
            self.restyled.push(node);
        }
    }

    fn set_text(&mut self, node: usize, content: String) {
        let Some(label) = self.label_of[node] else {
            return;
        };
        let label = self.labels[label].as_mut().expect("mounted label");
        if label.content != content {
            if let Some(text) = self.text.as_mut() {
                text.set_text(&mut label.paragraph, &content);
            }
            label.content = content;
            label.stale = true;
            self.layout_dirty = true;
            self.tree
                .mark_dirty(self.layout_nodes[node])
                .expect("every node was created in this tree");
            self.touch(node);
        }
    }

    fn flush(&mut self, scene: &mut Scene, width: f32, height: f32, scale: f32) -> usize {
        if self.panes.is_empty() {
            return 0;
        }
        let mut placed = 0;
        if self.layout_dirty || self.view != (width, height, scale) {
            let rescaled = self.view.2 != scale;
            self.view = (width, height, scale);
            self.lifted = false;
            loop {
                self.layout_dirty = false;
                self.lay_out(width, height);
                self.measure_rows();
                if !self.layout_dirty {
                    break;
                }
            }
            placed = self.place(scene, scale, rescaled);
            self.scroll_dirty = true;
        } else if std::mem::take(&mut self.lifted) {
            placed = self.place(scene, scale, false);
        }
        if std::mem::take(&mut self.scroll_dirty) {
            self.place_panes(scene, scale);
        }
        for label in self.recolored.drain(..) {
            let Some(label) = &self.labels[label] else {
                continue;
            };
            let glyphs = &mut scene[label.layer].glyphs;
            for (glyph, _) in &label.glyphs {
                if let Some(mut style) = glyphs.style(*glyph) {
                    style.color = label.paragraph.color();
                    glyphs.set_style(*glyph, style);
                }
            }
        }
        for node in self.restyled.drain(..) {
            if let Some((layer, quad)) = self.quads[node] {
                scene[layer].quads.set_style(quad, self.styles[node]);
            }
        }
        for at in 0..self.reimaged.len() {
            let node = self.reimaged[at];
            self.place_picture(scene, node, scale);
        }
        self.reimaged.clear();
        self.take_decoded(scene, scale);
        self.place_fields(scene, scale);
        placed
    }

    fn extent(&self, node: usize, axis: Axis) -> f64 {
        let layout = self.tree.unrounded_layout(self.layout_nodes[node]);
        let mut end = 0.0_f32;
        let mut next = self.first_child[node];
        while let Some(child) = next {
            let inner = self.tree.unrounded_layout(self.layout_nodes[child]);
            end = end.max(axis.component(
                inner.location.x + inner.size.width,
                inner.location.y + inner.size.height,
            ));
            next = self.next_sibling[child];
        }
        let padding = axis.component(layout.padding.right, layout.padding.bottom);
        let size = axis.component(layout.size.width, layout.size.height);
        f64::from((end + padding - size).max(0.0))
    }

    /// Gives every pane's layers their place on the screen: the offset its scrolling adds up
    /// to and the box it shows through. A pane that does not scroll has its parent's.
    fn place_panes(&mut self, scene: &mut Scene, scale: f32) {
        let edge = |value: f64| ((value * f64::from(scale)).round() / f64::from(scale)) as f32;
        for at in 0..self.pane_order.len() {
            let index = self.pane_order[at];
            if index == 0 {
                continue;
            }
            let outer = &self.panes[self.panes[index].parent];
            let (shift, outer_clip, outer_fade) = (outer.shift, outer.clip, outer.fade);
            let outer_transform = outer.transform;
            self.panes[index].fade = outer_fade * self.panes[index].opacity;
            match self.panes[index].node {
                Some(node) => {
                    if std::mem::take(&mut self.panes[index].stale) {
                        self.panes[index].extent = self
                            .measured_extent(index, node)
                            .unwrap_or_else(|| self.extent(node, self.panes[index].axis));
                    }
                    let frame = snap(self.frames[node], scale);
                    let shown = frame.at(frame.x + shift[0], frame.y + shift[1]);
                    let pane = &mut self.panes[index];
                    pane.scrolled = pane.scrolled.clamp(0.0, pane.extent);
                    if let Some(elastic) = &mut pane.elastic {
                        let by = elastic.offset();
                        if (by < 0.0 && pane.scrolled > 0.0)
                            || (by > 0.0 && pane.scrolled < pane.extent)
                            || (by != 0.0 && pane.extent == 0.0)
                        {
                            elastic.reset();
                        }
                    }
                    let by = pane.elastic.as_ref().map_or(0.0, Elastic::offset);
                    let distance = edge(pane.scrolled - pane.base + by);
                    pane.shift = match pane.axis {
                        Axis::Horizontal => [shift[0] - distance, shift[1]],
                        Axis::Vertical => [shift[0], shift[1] - distance],
                    };
                    let seen = outer_transform.bounds(shown);
                    pane.clip = Some(outer_clip.map_or(seen, |outer| intersection(seen, outer)));
                    pane.transform = outer_transform;
                    if let Some(thumb) = &pane.indicator {
                        thumb.place(scene, pane, shown, scale);
                    }
                }
                None => {
                    let turned = self.panes[index]
                        .turn
                        .map(|turn| (turn, self.frames[turn.node]));
                    let pane = &mut self.panes[index];
                    let [across, down] = pane.offset.map(|by| edge(f64::from(by)));
                    pane.shift = [shift[0] + across, shift[1] + down];
                    pane.clip = outer_clip;
                    pane.transform = match turned {
                        Some((turn, frame)) => {
                            let pivot = [
                                frame.x + frame.w / 2.0 + pane.shift[0],
                                frame.y + frame.h / 2.0 + pane.shift[1],
                            ];
                            Transform::around(pivot, turn.scale, turn.radians)
                                .then(&outer_transform)
                        }
                        None => outer_transform,
                    };
                }
            }
            let pane = &self.panes[index];
            for layer in pane.layers.iter() {
                let layer = &mut scene[layer];
                layer.set_offset(pane.shift);
                layer.set_clip(pane.clip);
                layer.set_opacity(pane.fade);
                layer.set_transform(pane.transform);
            }
        }
    }

    /// The upright box in the window around a rectangle of a pane's content.
    fn shown_rect(&self, pane: usize, rect: Rect) -> Rect {
        let pane = &self.panes[pane];
        let [x, y] = pane.shift;
        pane.transform.bounds(rect.at(rect.x + x, rect.y + y))
    }

    /// The point of a pane's content under a point of the window.
    fn content_at(&self, pane: usize, point: [f32; 2]) -> Option<[f32; 2]> {
        let pane = &self.panes[pane];
        let [x, y] = pane.transform.invert(point)?;
        Some([x - pane.shift[0], y - pane.shift[1]])
    }

    /// A point of the window as a pane's content sees it, before it scrolls: distances a finger
    /// travels compare in it.
    fn unturned(&self, pane: usize, point: [f32; 2]) -> [f32; 2] {
        self.panes[pane].transform.invert(point).unwrap_or(point)
    }

    /// The innermost pane under the point that has somewhere to scroll to.
    fn pane_at(&self, x: f32, y: f32) -> Option<usize> {
        let scrolls = |index: &usize| {
            let pane = &self.panes[*index];
            pane.extent > 0.0 && pane.clip.is_some_and(|clip| clip.contains(x, y))
        };
        self.pane_order.iter().rev().copied().find(scrolls)
    }

    fn along(&self, mut pane: usize, axis: Axis) -> Option<usize> {
        while pane != 0 {
            let current = &self.panes[pane];
            if current.axis == axis && current.extent > 0.0 {
                return Some(pane);
            }
            pane = current.parent;
        }
        None
    }

    fn scroll(&mut self, pane: usize, by: f32) -> bool {
        let pane = &mut self.panes[pane];
        let scrolled = (pane.scrolled + f64::from(by)).clamp(0.0, pane.extent);
        let reset = pane.elastic.as_mut().is_some_and(Elastic::reset);
        let moved = reset || scrolled != pane.scrolled;
        pane.scrolled = scrolled;
        self.scroll_dirty |= moved;
        moved
    }

    fn viewport_axis(&self, index: usize) -> f32 {
        let pane = &self.panes[index];
        pane.node.map_or(0.0, |node| {
            let frame = self.frames[node];
            pane.axis.component(frame.w, frame.h)
        })
    }

    fn drag_by(&mut self, index: usize, by: f32) -> bool {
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
        self.scroll_dirty |= moved;
        moved
    }

    /// Defer the upper bound until layout includes any count change from the same batch.
    fn scroll_to(&mut self, pane: usize, to: f64) {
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
        self.scroll_dirty = true;
    }

    /// The panes whose position moved since their signal was last written.
    fn moved(&mut self) -> Vec<(Signal<f64>, f64)> {
        let moved = |pane: &mut Pane| {
            let position = pane.position.filter(|_| pane.published != pane.scrolled)?;
            pane.published = pane.scrolled;
            Some((position, pane.scrolled))
        };
        self.panes.iter_mut().filter_map(moved).collect()
    }

    /// A touch went down; `true` when it stopped content that was coasting.
    fn drag_begin(&mut self, x: f32, y: f32, at: f64) -> bool {
        self.drag = None;
        let Some(pane) = self.pane_at(x, y) else {
            return false;
        };
        let mut caught = false;
        let mut ancestor = pane;
        while ancestor != 0 {
            let current = &mut self.panes[ancestor];
            caught |= current.momentum.stop();
            caught |= current.elastic.as_ref().is_some_and(|e| e.offset() != 0.0);
            ancestor = current.parent;
        }
        let [across, down] = self.unturned(pane, [x, y]);
        self.drag = Some(Drag {
            pane,
            start: [x, y],
            last: self.panes[pane].axis.component(across, down),
            scrolling: false,
            trail: vec![(at, [x, y])],
        });
        caught
    }

    /// Lock to the dominant axis when the finger travels beyond the tap threshold.
    fn drag_move(&mut self, x: f32, y: f32, at: f64) -> bool {
        let Some(mut drag) = self.drag.take() else {
            return false;
        };
        if !drag.scrolling {
            let dx = x - drag.start[0];
            let dy = y - drag.start[1];
            if dx.abs().max(dy.abs()) < SLOP {
                self.drag = Some(drag);
                return false;
            }
            let from = self.unturned(drag.pane, drag.start);
            let to = self.unturned(drag.pane, [x, y]);
            let axis = Axis::dominant(to[0] - from[0], to[1] - from[1]);
            let Some(pane) = self.along(drag.pane, axis) else {
                return true;
            };
            drag.pane = pane;
            drag.scrolling = true;
            let [across, down] = self.unturned(pane, [x, y]);
            drag.last = axis.component(across, down);
        }
        let [across, down] = self.unturned(drag.pane, [x, y]);
        let current = self.panes[drag.pane].axis.component(across, down);
        self.drag_by(drag.pane, drag.last - current);
        drag.last = current;
        drag.trail.retain(|(then, _)| at - then <= TRAIL);
        drag.trail.push((at, [x, y]));
        self.drag = Some(drag);
        true
    }

    /// The touch lifted; `true` when it left the content coasting.
    fn drag_end(&mut self, at: f64) -> bool {
        let Some(drag) = self.drag.take().filter(|drag| drag.scrolling) else {
            return false;
        };
        let axis = self.panes[drag.pane].axis;
        let recent = drag.trail.iter().find(|(then, _)| at - then <= TRAIL);
        let speed = match (recent, drag.trail.last()) {
            (Some(&(then, from)), Some(&(now, to))) if now > then => {
                let (from, to) = (self.unturned(drag.pane, from), self.unturned(drag.pane, to));
                axis.component(from[0] - to[0], from[1] - to[1]) / (now - then) as f32
            }
            _ => 0.0,
        };
        let returning = self.release_edge(drag.pane, speed);
        let pane = &mut self.panes[drag.pane];
        let moving =
            returning || (speed.is_finite() && speed.abs() >= FLING && pane.momentum.start(speed));
        if moving {
            pane.released_at = Some(at);
        }
        moving
    }

    fn release_edge(&mut self, index: usize, speed: f32) -> bool {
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

    /// Moves what is coasting by `dt` seconds of it; `true` while something still moves.
    fn coast(&mut self, dt: f32, now: Option<f64>) -> bool {
        let mut coasting = false;
        let dragging = self
            .drag
            .as_ref()
            .filter(|drag| drag.scrolling)
            .map(|d| d.pane);
        for at in 0..self.pane_order.len() {
            let index = self.pane_order[at];
            let pane = &mut self.panes[index];
            let dt = pane
                .released_at
                .take()
                .zip(now)
                .map_or(dt, |(released, now)| dt.min((now - released) as f32))
                .max(0.0);
            if let Some(elastic) = &mut pane.elastic
                && elastic.offset() != 0.0
            {
                if dragging != Some(index) {
                    coasting |= elastic.advance(dt);
                    self.scroll_dirty = true;
                }
                continue;
            }
            let Some(step) = pane.momentum.advance(dt) else {
                continue;
            };
            if step.distance == 0.0 {
                coasting |= step.moving;
                continue;
            }
            let moved = self.drag_by(index, step.distance);
            let returning = self.release_edge(index, step.velocity);
            let pane = &mut self.panes[index];
            let at_edge = pane.elastic.is_none()
                && (if step.distance > 0.0 {
                    pane.scrolled == pane.extent
                } else {
                    pane.scrolled == 0.0
                });
            if returning || !moved || at_edge {
                pane.momentum.stop();
            }
            coasting |= returning || (step.moving && moved && !at_edge);
        }
        coasting
    }

    fn lay_out(&mut self, width: f32, height: f32) {
        let Host {
            tree,
            label_of,
            labels,
            text,
            ..
        } = self;
        let space = Size {
            width: AvailableSpace::Definite(width),
            height: AvailableSpace::Definite(height),
        };
        tree.compute_layout_with_measure(self.layout_nodes[0], space, |input, _, node, style| {
            taffy::compute_leaf_layout(
                input,
                style,
                |_, _| 0.0,
                |known, available| {
                    let (Some(node), Some(text)) = (node, text.as_mut()) else {
                        return Size::ZERO;
                    };
                    let Some(label) = label_of[*node] else {
                        return Size::ZERO;
                    };
                    let label = labels[label].as_mut().expect("mounted label");
                    let limit = match (known.width, available.width) {
                        (Some(width), _) => Some(width),
                        (None, AvailableSpace::Definite(limit)) => Some(limit),
                        (None, AvailableSpace::MinContent) => Some(label.paragraph.min_width()),
                        (None, AvailableSpace::MaxContent) => None,
                    };
                    text.set_width(&mut label.paragraph, limit);
                    let (width, height) = label.paragraph.extent();
                    Size {
                        width: width.ceil(),
                        height,
                    }
                },
            )
        })
        .expect("the root is a node of this tree");
    }

    fn place(&mut self, scene: &mut Scene, scale: f32, everything: bool) -> usize {
        let mut placed = 0;
        let mut pending = std::mem::take(&mut self.pending);
        pending.push(0);
        while let Some(node) = pending.pop() {
            let layout = self.tree.unrounded_layout(self.layout_nodes[node]);
            let parent = self.parents[node];
            let origin = parent.map_or(Rect::default(), |parent| self.frames[parent]);
            let frame = Rect::new(
                origin.x + layout.location.x,
                origin.y + layout.location.y + self.lifts[node],
                layout.size.width,
                layout.size.height,
            );
            let before = self.frames[node];
            let inherited = parent.is_some_and(|parent| self.resized[parent]);
            if !(everything || inherited || self.touched[node] || frame != before) {
                continue;
            }
            let first = pending.len();
            let mut next = self.first_child[node];
            while let Some(child) = next {
                pending.push(child);
                next = self.next_sibling[child];
            }
            pending[first..].reverse();
            placed += 1;
            self.frames[node] = frame;
            self.touched[node] = false;
            self.resized[node] = frame.w != before.w || frame.h != before.h;

            let rect = snap(frame, scale);
            if let Some((layer, quad)) = self.quads[node] {
                scene[layer].quads.set_rect(quad, rect);
            }
            if let Some(label) = self.label_of[node] {
                let (inset, outset) = (layout.padding, layout.border);
                let (left, top) = (inset.left + outset.left, inset.top + outset.top);
                let content = Rect::new(
                    frame.x + left,
                    frame.y + top,
                    (frame.w - left - inset.right - outset.right).max(0.0),
                    (frame.h - top - inset.bottom - outset.bottom).max(0.0),
                );
                let at = snap(content, scale);
                self.place_label(scene, label, content, [at.x, at.y], scale);
            }
            if self.picture_of[node].is_some() {
                self.place_picture(scene, node, scale);
            }
            if let Some(pane) = self.pane_of[node] {
                self.panes[pane].stale = true;
            }
            if let Some(pane) = self.moved_of[node]
                && self.panes[pane].turn.is_some()
            {
                self.scroll_dirty = true;
            }
        }
        self.pending = pending;
        placed
    }

    fn place_label(
        &mut self,
        scene: &mut Scene,
        label: usize,
        frame: Rect,
        at: [f32; 2],
        scale: f32,
    ) {
        let Some(text) = self.text.as_mut() else {
            return;
        };
        let label = self.labels[label].as_mut().expect("mounted label");
        let layer = label.layer;
        let ([x, y], width) = (at, frame.w);
        if frame.w <= 0.0 || frame.h <= 0.0 {
            let layer = &mut scene[layer];
            for (glyph, _) in label.glyphs.drain(..) {
                layer.glyphs.remove(glyph);
            }
            for (picture, _) in label.pictures.drain(..) {
                layer.pictures.remove(picture);
            }
            label.shaped_for = None;
        } else if label.stale || label.shaped_for != Some((width, scale)) {
            let emitted = &mut self.emitted;
            text.set_width(&mut label.paragraph, Some(width));
            text.emit(
                &label.paragraph,
                scale,
                &mut scene.atlas,
                &mut scene.images,
                |glyph, ink| emitted.push((glyph, ink)),
            );
            let layer = &mut scene[layer];
            let (mut masks, mut colors) = (0, 0);
            for (relative, ink) in emitted.drain(..) {
                let rect = relative.at(x + relative.x, y + relative.y);
                match ink {
                    Ink::Mask(style) => {
                        keep(
                            &mut layer.glyphs,
                            &mut label.glyphs,
                            masks,
                            rect,
                            style,
                            relative,
                        );
                        masks += 1;
                    }
                    Ink::Color(style) => {
                        keep(
                            &mut layer.pictures,
                            &mut label.pictures,
                            colors,
                            rect,
                            style,
                            relative,
                        );
                        colors += 1;
                    }
                }
            }
            for (glyph, _) in label.glyphs.drain(masks..) {
                layer.glyphs.remove(glyph);
            }
            for (picture, _) in label.pictures.drain(colors..) {
                layer.pictures.remove(picture);
            }
            label.stale = false;
            label.shaped_for = Some((width, scale));
        } else if label.origin != at {
            let layer = &mut scene[layer];
            for (glyph, relative) in &label.glyphs {
                layer
                    .glyphs
                    .set_position(*glyph, x + relative.x, y + relative.y);
            }
            for (picture, relative) in &label.pictures {
                layer
                    .pictures
                    .set_position(*picture, x + relative.x, y + relative.y);
            }
        }
        label.origin = at;
    }

    /// The nearest of `node` and its ancestors that has a handler in `handlers`.
    fn handling<H>(&self, mut node: usize, handlers: &HashMap<usize, H>) -> Option<NodeRef> {
        loop {
            if handlers.contains_key(&node) {
                return Some(self.node_ref(node));
            }
            node = self.parents[node]?;
        }
    }

    fn node_ref(&self, node: usize) -> NodeRef {
        NodeRef {
            node,
            generation: self.generations[node],
        }
    }

    fn holds(&self, target: NodeRef) -> bool {
        self.generations.get(target.node) == Some(&target.generation)
    }
}

/// A text system that asks the platform which font covers text its fonts miss, and to draw the
/// color glyphs it does not read.
fn text_system() -> TextSystem {
    let mut text = TextSystem::new();
    if let Some(locate) = aratu_shell::font_locator() {
        text = text.with_locator(locate);
    }
    if let Some(draw) = aratu_shell::color_glyph_rasterizer() {
        text = text.with_color_rasterizer(draw);
    }
    text
}

/// Puts the label's `index`th instance of one kind at `rect`, reusing the slot it had.
fn keep<S: Copy + Default + PartialEq>(
    store: &mut Store<S>,
    kept: &mut Vec<(SlotId<S>, Rect)>,
    index: usize,
    rect: Rect,
    style: S,
    relative: Rect,
) {
    match kept.get_mut(index) {
        Some((slot, place)) => {
            store.set_rect(*slot, rect);
            store.set_style(*slot, style);
            *place = relative;
        }
        None => kept.push((store.insert(rect, style), relative)),
    }
}

fn intersection(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let right = (a.x + a.w).min(b.x + b.w);
    let bottom = (a.y + a.h).min(b.y + b.h);
    Rect::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
}

/// Rounds the edges of the box to the nearest physical pixel.
fn snap(frame: Rect, scale: f32) -> Rect {
    let edge = |value: f32| (value * scale).round() / scale;
    let (x, y) = (edge(frame.x), edge(frame.y));
    Rect::new(
        x,
        y,
        edge(frame.x + frame.w) - x,
        edge(frame.y + frame.h) - y,
    )
}

pub(crate) fn mount(scene: &mut Scene, root: Element) {
    let bindings = with(|host| {
        let mut bindings = Vec::new();
        *host = Host::default();
        host.open_pane(scene, None, 0);
        host.layout_dirty = true;
        host.add(scene, 0, root, None, &mut bindings);
        bindings
    });
    bind(bindings);
}

/// Starts the effects that keep the mounted nodes up to date. It runs outside the host: each
/// effect runs once here, and comes back into it.
fn bind(bindings: Vec<Binding>) {
    for binding in bindings {
        match binding {
            Binding::Layout(node, restyle) => effect(move || {
                let mut style = with(|host| host.layout_style(node));
                restyle(&mut style);
                with(|host| host.set_layout_style(node, style));
            }),
            Binding::Fill(node, color) => effect(move || {
                let color = color();
                with(|host| host.set_fill(node, color));
            }),
            Binding::Ink(node, color) => effect(move || {
                let color = color();
                with(|host| host.set_ink(node, color));
            }),
            Binding::Text(node, content) => effect(move || {
                let content = content();
                with(|host| host.set_text(node, content));
            }),
            Binding::Image(node, source) => effect(move || {
                let source = source();
                with(|host| host.set_image(node, source));
            }),
            Binding::Field(node, value) => effect(move || {
                let text = value.get();
                with(|host| host.field_value(node, text));
            }),
            Binding::Heights(pane, read) => effect(move || {
                let heights = read();
                with(|host| host.set_heights(pane, heights));
            }),
            Binding::Position(pane, position) => effect(move || {
                let to = position.get();
                with(|host| host.scroll_to(pane, to));
            }),
            Binding::Shown(pane, when) => effect(move || {
                let wanted = when();
                with(|host| host.want(pane, wanted));
            }),
            Binding::Each(pane, mut list) => effect(move || {
                let list = list();
                with(|host| host.want_list(pane, list));
            }),
            Binding::Motion(pane, motion) => effect(move || {
                let offset = motion.offset.as_ref().map(|by| by());
                let opacity = motion.opacity.as_ref().map(|opacity| opacity());
                let scale = motion.scale.as_ref().map(|by| by());
                let rotation = motion.rotation.as_ref().map(|radians| radians());
                with(|host| {
                    if let Some(by) = offset {
                        host.set_offset(pane, by);
                    }
                    if let Some(opacity) = opacity {
                        host.set_opacity(pane, opacity);
                    }
                    if let Some(by) = scale {
                        host.set_scale(pane, by);
                    }
                    if let Some(radians) = rotation {
                        host.set_rotation(pane, radians);
                    }
                });
            }),
        };
    }
}

/// What system UI covers at each edge of the view; a reactive property that reads it
/// follows the view.
pub fn safe_area() -> Insets {
    SAFE_AREA.with(|area| area.get())
}

/// Focuses the field under a point, or takes the focus away when there is none there.
pub(crate) fn press(scene: &Scene, x: f32, y: f32) -> bool {
    with(|host| host.press_field(scene, x, y))
}

pub(crate) fn key(key: Key, modifiers: Modifiers) {
    if key == Key::Character('v') && modifiers.command {
        if let Some(pasted) = aratu_shell::clipboard::read() {
            let line = pasted.replace(['\r', '\n'], " ");
            type_text(&line);
        }
        return;
    }
    let edited = with(|host| host.key_field(key, modifiers));
    finish(edited);
}

pub(crate) fn type_text(text: &str) {
    let edited = with(|host| host.type_field(text));
    finish(edited);
}

pub(crate) fn compose(text: &str) {
    let edited = with(|host| host.compose_field(text));
    finish(edited);
}

/// Takes the whole state of the focused field from an input method that keeps it itself.
pub(crate) fn restore(state: EditState) {
    let edited = with(|host| host.restore_field(state));
    finish(edited);
}

/// Writes what an edit changed and runs the submit it asked for, outside the host: both run
/// the app's code.
fn finish(edited: Edited) {
    if let Some(copied) = edited.copy.filter(|copied| !copied.is_empty()) {
        aratu_shell::clipboard::write(&copied);
    }
    if let Some((value, text)) = edited.write {
        value.set(text);
    }
    if let Some(node) = edited.submit
        && let Some((mut handler, text)) = with(|host| host.take_submit(node))
    {
        handler(&text);
        with(|host| host.give_back_submit(node, handler));
    }
}

/// What assistive technologies may read now, in reading order.
pub(crate) fn access_tree() -> Vec<Access> {
    with(|host| host.access_tree())
}

/// Does for an assistive technology what a tap on the element would do.
pub(crate) fn activate(id: u64) {
    let target = NodeRef::from_id(id);
    if with(|host| host.activate(target)) {
        tap(target);
    }
}

/// The caret of the focused field, in the window, and when it next blinks.
pub(crate) fn caret() -> (Option<[f32; 4]>, Option<Instant>) {
    with(|host| (host.caret_area(), host.next_blink(Instant::now())))
}

/// Moves on whenever a field, or which one has the focus, may have changed.
pub(crate) fn fields_revision() -> u64 {
    with(|host| host.fields_revision)
}

pub(crate) fn text_input() -> Option<TextInput> {
    with(|host| host.text_input())
}

/// Who decoders wake when an image is ready to be shown.
pub(crate) fn set_waker(waker: Waker) {
    with(|host| host.pictures.waker = Some(waker));
}

pub(crate) fn set_safe_area(insets: Insets) {
    SAFE_AREA.with(|area| {
        if untrack(|| area.get()) != insets {
            area.set(insets);
        }
    });
}

/// Applies what changed to the scene and returns how many nodes had to be placed again.
pub(crate) fn flush(scene: &mut Scene, width: f32, height: f32, scale: f32) -> usize {
    publish();
    let mut placed = with(|host| host.flush(scene, width, height, scale));
    while recycle(scene) {
        placed += with(|host| host.flush(scene, width, height, scale));
    }
    if publish() {
        placed += with(|host| host.flush(scene, width, height, scale));
    }
    placed
}

/// Gives the lists the rows their boxes show now; `true` when something changed.
fn recycle(scene: &mut Scene) -> bool {
    let (mut wanted, reuse) = with(|host| {
        let reuse = !host.regions_dirty;
        let mut wanted = if reuse {
            std::mem::take(&mut host.row_scratch.wanted)
        } else {
            Vec::new()
        };
        host.recycle(scene, &mut wanted);
        (wanted, reuse)
    });
    let changed = !wanted.is_empty();
    for wanted in wanted.drain(..) {
        match wanted {
            Wanted::Index(index, shows) => index.set(shows),
            Wanted::Row {
                pane,
                index,
                build,
                owner,
            } => {
                let build_row = || {
                    scope(|| {
                        let shown = signal(index);
                        (shown, build(shown))
                    })
                };
                let (scope, (shown, row)) = match owner {
                    Some(owner) => owner.run(build_row),
                    None => unowned(build_row),
                };
                let bindings = with(|host| host.add_row(scene, pane, row, shown, index, scope));
                scope.run(|| bind(bindings));
            }
            Wanted::Enter { pane, build, owner } => {
                let (content, element) = match owner {
                    Some(owner) => owner.run(|| scope(|| build())),
                    None => unowned(|| scope(|| build())),
                };
                match with(|host| host.enter(scene, pane, element, content)) {
                    Some(bindings) => content.run(|| bind(bindings)),
                    None => content.dispose(),
                }
            }
            Wanted::Leave(content) => content.dispose(),
            Wanted::Insert {
                pane,
                id,
                build,
                owner,
            } => {
                let (content, element) = match owner {
                    Some(owner) => owner.run(|| scope(build)),
                    None => unowned(|| scope(build)),
                };
                let bindings = with(|host| host.insert(scene, pane, id, element, content));
                content.run(|| bind(bindings));
            }
            Wanted::Arrange(pane) => with(|host| host.arrange(pane)),
        }
    }
    with(|host| {
        if reuse && wanted.capacity() >= host.row_scratch.wanted.capacity() {
            host.row_scratch.wanted = wanted;
        }
        changed || host.lifted || host.layout_dirty
    })
}

/// Writes the position signals of the panes that scrolled. It runs outside the host: the
/// effects that read them come back into it.
fn publish() -> bool {
    let moved = with(Host::moved);
    for (position, to) in &moved {
        position.set(*to);
    }
    !moved.is_empty()
}

pub(crate) fn scroll_at(x: f32, y: f32, dx: f32, dy: f32) -> bool {
    let axis = Axis::dominant(dx, dy);
    with(|host| {
        let Some(pane) = host.pane_at(x, y).and_then(|pane| host.along(pane, axis)) else {
            return false;
        };
        host.scroll(pane, axis.component(dx, dy))
    })
}

pub(crate) fn drag_begin(x: f32, y: f32, at: f64) -> bool {
    with(|host| host.drag_begin(x, y, at))
}

pub(crate) fn drag_move(x: f32, y: f32, at: f64) -> bool {
    with(|host| host.drag_move(x, y, at))
}

pub(crate) fn drag_end(at: f64) -> bool {
    with(|host| host.drag_end(at))
}

pub(crate) fn coast_at(dt: f32, now: f64) -> bool {
    with(|host| host.coast(dt, Some(now)))
}

#[cfg(test)]
pub(crate) fn coast(dt: f32) -> bool {
    with(|host| host.coast(dt, None))
}

/// The element with `on_tap` nearest to the point, going up through the parents.
/// The element a tap at the point goes to: the innermost one under it with `on_tap`.
pub(crate) fn tappable_at(scene: &Scene, x: f32, y: f32) -> Option<NodeRef> {
    let hit = scene.hit_test(x, y)?;
    with(|host| {
        let node = *host.by_quad.get(&(hit.layer, hit.quad))?;
        host.handling(node, &host.taps)
    })
}

/// The element a press at the point shows pressed: the innermost one under it with `on_press`.
pub(crate) fn pressable_at(scene: &Scene, x: f32, y: f32) -> Option<NodeRef> {
    let hit = scene.hit_test(x, y)?;
    with(|host| {
        let node = *host.by_quad.get(&(hit.layer, hit.quad))?;
        host.handling(node, &host.presses)
    })
}

pub(crate) fn tap(target: NodeRef) {
    let handler = with(|host| {
        host.holds(target)
            .then(|| host.taps.remove(&target.node))
            .flatten()
    });
    let Some(mut handler) = handler else {
        return;
    };
    handler();
    with(|host| {
        if host.holds(target) {
            host.taps.insert(target.node, handler);
        }
    });
}

fn set_pressed(target: NodeRef, down: bool) {
    let handler = with(|host| {
        host.holds(target)
            .then(|| host.presses.remove(&target.node))
            .flatten()
    });
    let Some(mut handler) = handler else {
        return;
    };
    handler(down);
    with(|host| {
        if host.holds(target) {
            host.presses.insert(target.node, handler);
        }
    });
}

/// A touch or click went down: focuses a field under it, shows the element under it pressed
/// and keeps where its tap would go. A touch that stops coasting content does neither. `true`
/// when a field took it.
pub(crate) fn pointer_down(scene: &mut Scene, x: f32, y: f32, touch: bool, now: f64) -> bool {
    let field = press(scene, x, y);
    let mut pointer = Pointer {
        tap: tappable_at(scene, x, y),
        press: pressable_at(scene, x, y),
    };
    if touch && drag_begin(x, y, now) {
        pointer = Pointer::default();
    }
    let pressed = pointer.press;
    with(|host| host.pointer = pointer);
    if let Some(target) = pressed {
        set_pressed(target, true);
    }
    field
}

/// A touch moved; once it scrolls, it neither taps nor shows anything pressed.
pub(crate) fn pointer_move(x: f32, y: f32, touch: bool, now: f64) {
    if !(touch && drag_move(x, y, now)) {
        return;
    }
    let released = with(|host| {
        host.pointer.tap = None;
        host.pointer.press.take()
    });
    if let Some(target) = released {
        set_pressed(target, false);
    }
}

/// The pointer lifted: what it pressed is released, and it taps the element it went down on if
/// it lifts over it. `true` when a touch left content coasting.
pub(crate) fn pointer_up(scene: &Scene, x: f32, y: f32, touch: bool, now: f64) -> bool {
    let coasting = touch && drag_end(now);
    let Pointer { tap: target, press } = with(|host| std::mem::take(&mut host.pointer));
    if let Some(pressed) = press {
        set_pressed(pressed, false);
    }
    if let Some(target) = target
        && tappable_at(scene, x, y) == Some(target)
    {
        tap(target);
    }
    coasting
}

#[cfg(test)]
mod retention;
