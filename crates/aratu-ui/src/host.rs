mod access;
mod baking;
mod compact;
mod detail;
mod elastic;
mod ending;
mod fields;
#[cfg(any(target_os = "android", test))]
mod fling;
mod gestures;
mod glide;
mod guests;
mod handles;
#[cfg(test)]
mod held;
mod indicator;
mod keys;
mod light;
mod links;
mod mark;
mod measure;
mod momentum;
mod passage;
mod pictures;
mod pinches;
mod pinned;
mod reveal;
mod shift;
mod stretch;
mod trim;

#[cfg(test)]
pub(crate) use baking::thaw_at;
pub(crate) use baking::{bake, catch_up, is_told, thaw};
use elastic::Elastic;
use ending::{Lag, Sprung, laggards};
pub(crate) use fields::CARET_WIDTH;
use fields::{Edited, Field};
pub(crate) use gestures::{DoubleTap, PanSpec, Press, Step, Tap};
use gestures::{Finger, Presses};
pub use gestures::{Pan, PanAxis, PanPhase, Tapped};
#[cfg(test)]
pub(crate) use gestures::{
    drag_begin, drag_end, drag_move, pointer_down, pointer_move, pointer_up, tappable_at,
};
pub(crate) use gestures::{
    finger_down, finger_move, finger_up, hold, hold_due, pointer_cancel, tap,
};
use glide::Glide;
use guests::Guests;
use handles::Handles;
#[cfg(test)]
pub(crate) use handles::Manner;
#[cfg(test)]
pub(crate) use held::held;
use indicator::Indicator;
use keys::{Changed, Was, come_in, name_rows};
use light::{Held, Kept, Thing};
use links::{Link, LinkRef, tap_link};
use mark::Mark;
use momentum::Momentum;
use passage::Departing;
use pictures::Pictures;
pub use pinches::Pinch;
use pinches::Pinching;
pub(crate) use pinches::{PinchHandler, spread, spread_ended};
use pinned::{Pinned, Stick};
pub(crate) use shift::Aside;
use shift::Shifting;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

use aratu_layout::{Contents, Length, Room, Side, Style, Tree};
use aratu_reactive::{Effect, Scope, Signal, effect, scope, signal, unowned, untrack};
use aratu_scene::{
    GlyphStyle, ImageStyle, LayerId, Placement, QuadId, QuadStyle, Reach, Rect, Rgba, Scene,
    Transform,
};
use aratu_shell::trace::within;
use aratu_shell::{
    Access, AccessAction, Appearance, EditState, Insets, Key, Life, Modifiers, NativeView,
    TextInput, Waker,
};
use aratu_text::{Emitted, FontFamily, Icon, Paragraph, TextStyle, TextSystem};
use rustc_hash::{FxHashMap, FxHashSet};
use stretch::Stretch;
use trim::{Trim, add_shadow, gradient_style};

use crate::animation::{self, spring, spring_back, spring_then};
use crate::clock;
use crate::element::{
    AccessSpec, Axis, Content, Element, FaceSpec, Filling, Gradient, Handlers, ImageSource,
    KeyedList, Keys, MotionSpec, Prop, Restyle, Shadow, TextSpec,
};
use crate::heights::Heights;
use crate::rich::Span;
use crate::transition::Passage;

/// Maximum combined string and glyph capacity kept by a vacant label slot.
const VACANT_LABEL_BYTES: usize = 4096;
/// Rows a list keeps mounted beyond the ones in its box, at each end.
const OVERSCAN: usize = 2;
/// How far a list scrolls before its rows get a nearer origin: `f32` is exact enough to here.
const REBASE: f64 = 65_536.0;
/// How many pixels thick a box is taken for a line up to.
const LINE: f32 = 8.0;
/// Frames told one by one after a change took the motion back, in case more changes follow.
const RESTLESS: u8 = 2;

/// The texts of a screen, as its layout measures them.
struct Texts<'a> {
    label_of: &'a [Option<usize>],
    labels: &'a mut [Option<Label>],
    text: Option<&'a mut TextSystem>,
}

impl Texts<'_> {
    fn measure(
        &mut self,
        node: usize,
        ask: impl FnOnce(&mut TextSystem, &mut Paragraph) -> f32,
    ) -> f32 {
        let label = self.label_of[node].and_then(|label| self.labels[label].as_mut());
        match (label, self.text.as_deref_mut()) {
            (Some(label), Some(text)) => ask(text, &mut label.paragraph),
            _ => 0.0,
        }
    }
}

impl Contents for Texts<'_> {
    fn width(&mut self, node: usize, room: Room) -> f32 {
        self.measure(node, |text, paragraph| {
            let limit = match room {
                Room::Least => Some(paragraph.min_width()),
                Room::Most => None,
                Room::Within(width) => Some(width),
            };
            text.size_in(paragraph, limit).0.ceil()
        })
    }

    fn height(&mut self, node: usize, width: f32) -> f32 {
        self.measure(node, |text, paragraph| {
            text.size_in(paragraph, Some(width)).1
        })
    }

    fn baseline(&mut self, node: usize, width: f32) -> f32 {
        self.measure(node, |text, paragraph| {
            text.baseline_in(paragraph, Some(width))
        })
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

/// A node and its slot's generation, so that nothing reaches whatever takes the slot next.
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

enum Binding {
    Rows(usize, Option<Box<dyn Fn() -> Heights>>, Option<Keys>),
    Layout(usize, Restyle),
    Fill(usize, Box<dyn Fn() -> Rgba>),
    Ink(usize, Box<dyn Fn() -> Rgba>),
    Text(usize, Box<dyn Fn() -> String>),
    Icon(usize, Box<dyn Fn() -> Icon>),
    Spans(usize, Box<dyn Fn() -> Vec<Span>>),
    Image(usize, Box<dyn Fn() -> ImageSource>),
    Field(usize, Box<dyn Fn() -> String>),
    FieldInk(usize, Box<dyn Fn() -> Rgba>),
    Border(usize, Box<dyn Fn() -> Rgba>),
    Edge(usize, usize, Box<dyn Fn() -> Rgba>),
    Gradient(usize, Box<dyn Fn() -> Gradient>),
    Shadow(usize, Box<dyn Fn() -> Shadow>),
    Focus(usize, Signal<bool>),
    Position(usize, Signal<f64>),
    Shown(usize, Box<dyn Fn() -> bool>),
    Each(usize, Box<dyn FnMut() -> KeyedList>),
    Motion(usize, Rc<Motion>),
}

/// The reactive motion of one element, in one effect: animations change several of them at once.
#[derive(Default)]
struct Motion {
    offset: Option<Box<dyn Fn() -> [f32; 2]>>,
    opacity: Option<Box<dyn Fn() -> f32>>,
    scale: Option<Box<dyn Fn() -> f32>>,
    rotation: Option<Box<dyn Fn() -> f32>>,
    slide: Option<Box<dyn Fn() -> [f32; 2]>>,
    stretch: Option<Box<dyn Fn() -> [f32; 2]>>,
    lag: Option<Signal<f32>>,
}

impl Motion {
    fn is_empty(&self) -> bool {
        self.offset.is_none()
            && self.opacity.is_none()
            && self.scale.is_none()
            && self.rotation.is_none()
            && self.slide.is_none()
            && self.stretch.is_none()
            && self.lag.is_none()
    }
}

/// The rows of a list, mounted near its box; each shows whichever index its signal holds.
struct Rows {
    heights: Heights,
    keys: Option<Keys>,
    changed: Option<Changed>,
    settled: bool,
    gap: f32,
    measured_width: Option<f32>,
    trim: bool,
    build: Rc<dyn Fn(Signal<usize>) -> Element>,
    spacer: usize,
    mounted: Vec<Row>,
    window: (usize, usize),
    heads: Option<Rc<[usize]>>,
    pinned: Vec<Pinned>,
    pinned_for: Option<(usize, usize, f64)>,
}

struct Row {
    height: Option<f32>,
    scope: Scope,
    node: usize,
    index: Signal<usize>,
    shows: usize,
    key: Option<u64>,
    was: Option<Was>,
}

/// What a list or a region needs done outside the host, as it runs the app's code.
enum Wanted {
    Index(Signal<usize>, usize),
    Row {
        pane: usize,
        index: usize,
        build: Rc<dyn Fn(Signal<usize>) -> Element>,
        owner: Option<Scope>,
        pinned: bool,
    },
    Enter {
        pane: usize,
        build: Rc<dyn Fn() -> Element>,
        owner: Option<Scope>,
        comes: bool,
    },
    Leave(Scope),
    Depart(Passage, usize),
    Insert {
        pane: usize,
        id: u32,
        build: Box<dyn FnOnce() -> Element>,
        owner: Option<Scope>,
        comes: bool,
    },
    Arrange(usize),
}

#[derive(Default)]
struct RowScratch {
    covered: Vec<bool>,
    free: Vec<usize>,
    placements: Vec<(usize, f32, Option<f32>)>,
    wanted: Vec<Wanted>,
    unpinned: Vec<usize>,
}

/// The children an `each` keeps, by id, and what is still to be done to them.
struct Keyed {
    container: usize,
    fixed: Vec<usize>,
    mounted: FxHashMap<u32, (usize, Scope)>,
    wanted: Option<Vec<u32>>,
    settled: bool,
    builders: FxHashMap<u32, Box<dyn FnOnce() -> Element>>,
}

/// What a `show` holds: how to build its content, whether to, and what is mounted.
struct Region {
    build: Rc<dyn Fn() -> Element>,
    wrapper: usize,
    wanted: bool,
    settled: bool,
    mounted: Option<(usize, Scope)>,
}

/// A block of text: its content and box, and the glyphs some rows of it have in the scene.
struct Label {
    content: String,
    written: [f32; 3],
    paragraph: Paragraph,
    glyphs: Vec<Kept<GlyphStyle>>,
    pictures: Vec<Kept<ImageStyle>>,
    rows: Range<usize>,
    shown_for: Option<(Option<f32>, f32)>,
    drawn_at: [f32; 2],
    origin: [f32; 2],
    frame: Rect,
    layer: LayerId,
    pane: Option<usize>,
}

/// What moves and is cut together: the screen, or the inside of one scroll element.
struct Pane {
    node: Option<usize>,
    parent: usize,
    layers: PaneLayers,
    sealed: bool,
    axis: Axis,
    indicator: Option<Indicator>,
    elastic: Option<Elastic>,
    lag: Option<Lag>,
    scrolled: f64,
    extent: f64,
    base: f64,
    rows: Option<Box<Rows>>,
    region: Option<Box<Region>>,
    keyed: Option<Box<Keyed>>,
    offset: [f32; 2],
    opacity: f32,
    fade: f32,
    owner: Option<Scope>,
    shift: [f32; 2],
    clip: Option<Rect>,
    stale: bool,
    departing: bool,
    momentum: Momentum,
    released_at: Option<f64>,
    position: Option<Signal<f64>>,
    tie: Option<Effect>,
    published: f64,
    overlay: Option<usize>,
    turn: Option<Turn>,
    stretch: Option<Box<Stretch>>,
    transform: Transform,
    culls: bool,
    lit: Option<Rect>,
    strays: [f32; 2],
    holds: Vec<Held>,
    grown: f32,
    detail: f32,
    paged: bool,
    stick: Option<Stick>,
}

/// What an element's pane does by the element's box: grow and turn about it, and slide by it.
#[derive(Clone, Copy)]
struct Turn {
    node: usize,
    scale: f32,
    radians: f32,
    slide: [f32; 2],
}

/// A pane's scene layers in paint order; the first is inline, as nearly every pane has one.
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

impl Pane {
    fn placement(&self) -> Placement {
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

/// The mounted screen: one column per property, indexed by node.
struct Host {
    tree: Tree,
    pending: Vec<usize>,
    frames: Vec<Rect>,
    lifts: Vec<f32>,
    noted: Vec<bool>,
    touched: Vec<bool>,
    resized: Vec<bool>,
    styles: Vec<QuadStyle>,
    quads: Vec<Option<(LayerId, QuadId)>>,
    trims: FxHashMap<usize, Trim>,
    label_of: Vec<Option<usize>>,
    labels: Vec<Option<Label>>,
    picture_of: Vec<Option<usize>>,
    pictures: Pictures,
    guests: Guests,
    unlit: Vec<Thing>,
    reimaged: Vec<usize>,
    fields: FxHashMap<usize, Field>,
    access_specs: FxHashMap<usize, AccessSpec>,
    focused: Option<usize>,
    focus_told: Option<Option<usize>>,
    abandoned: Option<Signal<bool>>,
    summons: bool,
    came: bool,
    mark: Mark,
    passages: FxHashMap<usize, Passage>,
    departing: Vec<Departing>,
    shifts: FxHashMap<usize, Shifting>,
    shifted: Vec<Aside>,
    sprung: Vec<Sprung>,
    rekeyed: Vec<usize>,
    unnamed: Vec<(usize, usize, usize)>,
    coming: Vec<Passage>,
    renewed: Vec<usize>,
    still: bool,
    blink_from: Instant,
    fields_stale: bool,
    fields_revision: u64,
    selecting: Option<usize>,
    presses_in_row: Presses,
    revealing: bool,
    covered: f32,
    emitted: Vec<Emitted>,
    taps: FxHashMap<usize, Tap>,
    presses: FxHashMap<usize, Press>,
    links: FxHashMap<usize, Vec<Link>>,
    holds: FxHashMap<usize, Tap>,
    doubles: FxHashMap<usize, DoubleTap>,
    steps: FxHashMap<usize, Step>,
    pans: FxHashMap<usize, PanSpec>,
    pinches: FxHashMap<usize, PinchHandler>,
    generations: Vec<u32>,
    fingers: Vec<Finger>,
    pinch: Option<Pinching>,
    by_quad: FxHashMap<(LayerId, QuadId), usize>,
    text: Option<TextSystem>,
    font: Option<&'static FontFamily>,
    panes: Vec<Pane>,
    motions: Vec<Option<(Effect, Rc<Motion>)>>,
    baked: Vec<(usize, Rc<Motion>)>,
    glides: Vec<Glide>,
    strayed: bool,
    restless: u8,
    sharpen_at: Option<Instant>,
    pane_order: Vec<usize>,
    measured_panes: Vec<usize>,
    row_scratch: RowScratch,
    pane_of_layer: FxHashMap<LayerId, usize>,
    painted: Vec<u32>,
    free_nodes: Vec<usize>,
    free_labels: Vec<usize>,
    generation_floor: u32,
    freed: usize,
    sparse_since: Option<Instant>,
    free_panes: Vec<usize>,
    regions_dirty: bool,
    mounting: Option<Scope>,
    pane_of: Vec<Option<usize>>,
    moved_of: Vec<Option<usize>>,
    scroll_dirty: bool,
    lifted: bool,
    handles: Handles,
    view: (f32, f32, f32),
    layout_dirty: bool,
    restyled: Vec<usize>,
    retrimmed: Vec<usize>,
    recolored: Vec<usize>,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            tree: Tree::new(),
            pending: Vec::new(),
            frames: Vec::new(),
            lifts: Vec::new(),
            noted: Vec::new(),
            touched: Vec::new(),
            resized: Vec::new(),
            styles: Vec::new(),
            quads: Vec::new(),
            trims: FxHashMap::default(),
            label_of: Vec::new(),
            labels: Vec::new(),
            picture_of: Vec::new(),
            pictures: Pictures::default(),
            guests: Guests::default(),
            unlit: Vec::new(),
            reimaged: Vec::new(),
            fields: FxHashMap::default(),
            access_specs: FxHashMap::default(),
            focused: None,
            focus_told: Some(None),
            abandoned: None,
            summons: false,
            came: false,
            mark: Mark::default(),
            passages: FxHashMap::default(),
            departing: Vec::new(),
            shifts: FxHashMap::default(),
            shifted: Vec::new(),
            sprung: Vec::new(),
            rekeyed: Vec::new(),
            unnamed: Vec::new(),
            coming: Vec::new(),
            renewed: Vec::new(),
            still: false,
            blink_from: clock::now(),
            fields_stale: false,
            fields_revision: 0,
            selecting: None,
            presses_in_row: Presses::default(),
            revealing: false,
            covered: 0.0,
            emitted: Vec::new(),
            taps: FxHashMap::default(),
            presses: FxHashMap::default(),
            links: FxHashMap::default(),
            holds: FxHashMap::default(),
            doubles: FxHashMap::default(),
            steps: FxHashMap::default(),
            pans: FxHashMap::default(),
            pinches: FxHashMap::default(),
            generations: Vec::new(),
            fingers: Vec::new(),
            pinch: None,
            by_quad: FxHashMap::default(),
            text: None,
            font: None,
            panes: Vec::new(),
            motions: Vec::new(),
            baked: Vec::new(),
            glides: Vec::new(),
            strayed: false,
            restless: 0,
            sharpen_at: None,
            pane_order: Vec::new(),
            measured_panes: Vec::new(),
            row_scratch: RowScratch::default(),
            pane_of_layer: FxHashMap::default(),
            painted: Vec::new(),
            free_nodes: Vec::new(),
            free_labels: Vec::new(),
            generation_floor: 0,
            freed: 0,
            sparse_since: None,
            free_panes: Vec::new(),
            regions_dirty: false,
            mounting: None,
            pane_of: Vec::new(),
            moved_of: Vec::new(),
            scroll_dirty: false,
            lifted: false,
            handles: Handles::default(),
            view: (0.0, 0.0, 0.0),
            layout_dirty: false,
            restyled: Vec::new(),
            retrimmed: Vec::new(),
            recolored: Vec::new(),
        }
    }
}

thread_local! {
    static SAFE_AREA: Signal<Insets> = unowned(|| signal(Insets::default()));
    static LIFE: Signal<Life> = unowned(|| signal(Life::Active));
    static APPEARANCE: Signal<Appearance> = unowned(|| signal(Appearance::Light));
    static TEXT_SCALE: Signal<f32> = unowned(|| signal(1.0));
    static HOST: RefCell<Host> = RefCell::new(Host::default());
}

fn with<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    HOST.with_borrow_mut(f)
}

/// Hangs a node from the top of its parent, as wide as it is and out of its flow.
fn hang(layout: &mut Style) {
    layout.absolute = true;
    for side in [Side::Left, Side::Top, Side::Right] {
        layout.set(side, Length::Points(0.0));
    }
    layout.set(Side::Bottom, Length::Auto);
}

/// A text's style at `scale` times the size, line height and letter spacing it was written with.
fn scaled(
    style: TextStyle,
    [size, line_height, letter_spacing]: [f32; 3],
    scale: f32,
) -> TextStyle {
    TextStyle {
        size: size * scale,
        line_height: (line_height * scale).round(),
        letter_spacing: letter_spacing * scale,
        ..style
    }
}

impl Host {
    /// The layer that what paints next in `pane` goes into, until `leave_layer` is told that it left.
    fn layer_in(&mut self, scene: &mut Scene, pane: usize) -> LayerId {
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
        self.painted[layer.index()] += 1;
        layer
    }

    /// Gives a pane one more layer, with nothing painted in it yet.
    fn give_layer(&mut self, layer: LayerId, pane: usize) {
        let at = layer.index();
        if at >= self.painted.len() {
            self.painted.resize(at + 1, 0);
        }
        self.painted[at] = 0;
        self.pane_of_layer.insert(layer, pane);
        self.panes[pane].layers.push(layer);
        self.scroll_dirty = true;
    }

    /// Notes that something painted in a layer left it. With nothing in it any more the layer goes,
    /// but for the first of its pane, or each pane between others would leave one behind.
    fn leave_layer(&mut self, scene: &mut Scene, layer: LayerId) {
        let Some(painted) = self.painted.get_mut(layer.index()) else {
            return;
        };
        *painted = painted.saturating_sub(1);
        if *painted > 0 {
            return;
        }
        let Some(pane) = self.pane_of_layer.get(&layer) else {
            return;
        };
        let Pane { layers, sealed, .. } = &mut self.panes[*pane];
        let Some(at) = layers.rest.iter().position(|one| *one == layer) else {
            return;
        };
        *sealed |= at + 1 == layers.rest.len();
        layers.rest.remove(at);
        self.pane_of_layer.remove(&layer);
        scene.remove_layer(layer);
    }

    /// The topmost layer a pane and the ones inside it paint in the flow with.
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

    /// A pane inside `parent`, above all that `parent` has painted and below what it paints next.
    fn open_pane(&mut self, scene: &mut Scene, node: Option<usize>, parent: usize) -> usize {
        let below = match self.panes.is_empty() {
            true => None,
            false => self.top_of(scene, parent),
        };
        let mut pane = Pane::new(node, parent);
        let within = self.panes.get(parent).is_some_and(|outer| outer.culls);
        pane.culls = light::may_cull() && (node.is_some() || within);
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
        self.give_layer(layer, index);
        index
    }

    /// A slot that is free or new, for a node with nothing in it yet.
    fn alloc(&mut self, style: QuadStyle) -> usize {
        if let Some(node) = self.free_nodes.pop() {
            self.frames[node] = Rect::default();
            self.styles[node] = style;
            return node;
        }
        self.frames.push(Rect::default());
        self.lifts.push(0.0);
        self.noted.push(false);
        self.touched.push(false);
        self.resized.push(false);
        self.styles.push(style);
        self.quads.push(None);
        self.label_of.push(None);
        self.picture_of.push(None);
        self.pane_of.push(None);
        self.moved_of.push(None);
        self.generations.push(self.generation_floor);
        self.frames.len() - 1
    }

    fn add(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        mut element: Element,
        parent: Option<usize>,
        bindings: &mut Vec<Binding>,
    ) -> usize {
        let field = element.take_field();
        let shift = element.take_shift();
        let mut trim = element.trim.take();
        let gradient = trim.as_mut().and_then(|trim| trim.gradient.take());
        let fill = match &element.background {
            _ if gradient.is_some() => Some(Rgba::TRANSPARENT),
            Some(Prop::Fixed(color)) => Some(*color),
            Some(Prop::Reactive(_)) => Some(Rgba::TRANSPARENT),
            None => {
                let touched = element.handlers.as_ref().is_some_and(|of| of.are_touched());
                let spans = (element.text.as_ref())
                    .is_some_and(|text| matches!(text.content, Content::Spans(_)));
                (field.is_some() || touched || spans).then_some(Rgba::TRANSPARENT)
            }
        };
        let (width, border) = element.border;
        let (border_color, borders) = match border {
            Prop::Fixed(color) => (color, None),
            Prop::Reactive(colors) => (Rgba::TRANSPARENT, Some(colors)),
        };
        let (radius, corners) = element.round;
        let style = match &gradient {
            Some(Prop::Fixed(gradient)) => gradient_style(*gradient),
            Some(Prop::Reactive(_)) => gradient_style(Gradient::default()),
            None => QuadStyle::fill(fill.unwrap_or(Rgba::TRANSPARENT)).border(width, border_color),
        };
        let style = style.radius(radius).corners(corners);
        let node = self.alloc(style);
        self.tree
            .insert(node, element.layout, element.text.is_some());
        if let Some(parent) = parent {
            self.tree.append(parent, node);
        }
        let pane = match element.overlay {
            true => self.overlay_of(scene, pane),
            false => pane,
        };
        self.noted[node] = trim.is_some()
            || field.is_some()
            || element.motion.is_some()
            || element.handlers.is_some()
            || element.access.is_some()
            || matches!(element.filling.as_deref(), Some(Filling::Guest(_)));
        let pane = match element.motion {
            Some(motion) => self.add_motion(scene, pane, node, *motion, bindings),
            None => pane,
        };
        if let Some(shift) = shift {
            self.add_shift(node, shift);
        }
        if trim.is_some() || fill.is_some() {
            let layer = self.layer_in(scene, pane);
            let shadow = trim.as_mut().and_then(|trim| trim.shadow.take());
            let shadow = shadow.map(|shadow| add_shadow(scene, layer, node, shadow, bindings));
            if fill.is_some() {
                let quad = self.insert_quad(scene, layer, node, style);
                self.quads[node] = Some((layer, quad));
            }
            if let Some(trim) = trim {
                let border = (gradient.is_some() && width > 0.0).then(|| {
                    let line = QuadStyle::fill(Rgba::TRANSPARENT).border(width, border_color);
                    let line = line.radius(radius).corners(corners);
                    (self.insert_quad(scene, layer, node, line), line)
                });
                let edges = self.add_edges(scene, layer, node, trim.edges, bindings);
                let trim = Trim {
                    layer,
                    shadow,
                    border,
                    edges,
                };
                self.trims.insert(node, trim);
            }
        }
        if let Some(handlers) = element.handlers {
            self.add_handlers(node, *handlers);
        }
        if let Some(access) = element.access {
            self.access_specs.insert(node, *access);
        }
        match element.filling.map(|filling| *filling) {
            Some(Filling::Picture(spec)) => {
                let source = match spec.source {
                    Prop::Fixed(source) => source,
                    Prop::Reactive(source) => {
                        let first = untrack(&source);
                        bindings.push(Binding::Image(node, source));
                        first
                    }
                };
                self.add_picture(scene, pane, node, source, spec.fit, element.round);
            }
            Some(Filling::Guest(view)) => {
                self.add_guest(scene, pane, node, view, element.round);
            }
            None => {}
        }
        match (gradient, element.background) {
            (Some(Prop::Reactive(read)), _) => bindings.push(Binding::Gradient(node, read)),
            (None, Some(Prop::Reactive(color))) => bindings.push(Binding::Fill(node, color)),
            _ => {}
        }
        if let Some(colors) = borders {
            bindings.push(Binding::Border(node, colors));
        }
        for restyle in element.restyles {
            bindings.push(Binding::Layout(node, restyle));
        }

        match element.text {
            Some(spec) => self.add_label(scene, pane, node, spec, bindings),
            None => {
                let mut scroll = element.scroll;
                let inside = match (&scroll, element.region) {
                    (None, None) if element.keyed.is_some() => self.open_pane(scene, None, pane),
                    (None, Some(region)) => {
                        let inside = self.open_pane(scene, None, pane);
                        self.pane_of[node] = Some(inside);
                        self.panes[inside].region = Some(Box::new(Region {
                            build: region.build,
                            wrapper: node,
                            wanted: false,
                            settled: false,
                            mounted: None,
                        }));
                        bindings.push(Binding::Shown(inside, region.when));
                        inside
                    }
                    (Some(scroll), _) => {
                        let inside = self.open_pane(scene, Some(node), pane);
                        self.panes[inside].axis = scroll.axis;
                        self.panes[inside].culls &= scroll.rows.is_none();
                        self.panes[inside].elastic = scroll.elastic.then(Elastic::default);
                        self.panes[inside].paged = scroll.paged;
                        self.pane_of[node] = Some(inside);
                        if let Some(position) = scroll.position {
                            self.panes[inside].position = Some(position);
                            bindings.push(Binding::Position(inside, position));
                        }
                        inside
                    }
                    (None, None) => pane,
                };
                for child in element.children {
                    self.add(scene, inside, child, Some(node), bindings);
                }
                if let Some(rows) = scroll.as_mut().and_then(|scroll| scroll.rows.take()) {
                    let gap = element.layout.gap.max(0.0);
                    let (heights, read) = match rows.heights {
                        Prop::Fixed(heights) => (heights, None),
                        Prop::Reactive(read) => (Heights::Variable(Vec::new()), Some(read)),
                    };
                    if read.is_some() || rows.keys.is_some() {
                        bindings.push(Binding::Rows(inside, read, rows.keys.clone()));
                    }
                    if matches!(heights, Heights::Measured(_)) {
                        self.measured_panes.push(inside);
                    }
                    let height = heights.extent(gap) as f32;
                    let spacer = crate::element::column().height(height);
                    let spacer = self.add(scene, inside, spacer, Some(node), bindings);
                    self.panes[inside].rows = Some(Box::new(Rows {
                        heights,
                        keys: rows.keys,
                        changed: None,
                        settled: false,
                        gap,
                        measured_width: None,
                        trim: false,
                        build: rows.build,
                        spacer,
                        mounted: Vec::new(),
                        window: (0, 0),
                        heads: rows.heads.filter(|_| rows.sticky),
                        pinned: Vec::new(),
                        pinned_for: None,
                    }));
                }
                if let Some(color) = scroll.and_then(|scroll| scroll.indicator) {
                    let layer = scene.insert_layer(self.top_of(scene, inside));
                    self.pane_of_layer.insert(layer, inside);
                    self.panes[inside].indicator = Some(Indicator::new(scene, layer, color));
                }
                if let Some(keyed) = element.keyed {
                    self.pane_of[node] = Some(inside);
                    self.panes[inside].keyed = Some(Box::new(Keyed {
                        container: node,
                        fixed: self.tree.children(node).collect(),
                        mounted: FxHashMap::default(),
                        wanted: None,
                        settled: false,
                        builders: FxHashMap::default(),
                    }));
                    bindings.push(Binding::Each(inside, keyed.list));
                }
            }
        }
        if let Some(mut spec) = field {
            let shows = std::mem::replace(&mut spec.shows, Prop::Fixed(String::new()));
            let focus = spec.focused.map(|focused| Binding::Focus(node, focused));
            let inks = spec.inks.take().map(|inks| Binding::FieldInk(node, inks));
            self.add_field(node, *spec);
            match shows {
                Prop::Fixed(text) => self.field_value(node, text),
                Prop::Reactive(read) => bindings.push(Binding::Field(node, read)),
            }
            bindings.extend(inks);
            bindings.extend(focus);
        }
        node
    }

    /// Has a node move with no layout as `spec` says; gives the pane that it is in.
    fn add_motion(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        spec: MotionSpec,
        bindings: &mut Vec<Binding>,
    ) -> usize {
        if let Some(passage) = spec.passage {
            self.passages.insert(node, passage);
        }
        let turned = spec.scale.is_some() || spec.rotation.is_some() || spec.slide.is_some();
        let stays = !turned && spec.offset.is_none() && spec.opacity.is_none();
        if stays && spec.passage.is_none() {
            return pane;
        }
        let own = self.open_pane(scene, None, pane);
        self.moved_of[node] = Some(own);
        if turned {
            self.panes[own].turn = Some(Turn {
                node,
                scale: 1.0,
                radians: 0.0,
                slide: [0.0, 0.0],
            });
        }
        let mut motion = Motion::default();
        match spec.offset {
            Some(Prop::Fixed(by)) => self.panes[own].offset = by,
            Some(Prop::Reactive(by)) => motion.offset = Some(by),
            None => {}
        }
        match spec.opacity {
            Some(Prop::Fixed(opacity)) => self.panes[own].opacity = opacity,
            Some(Prop::Reactive(opacity)) => motion.opacity = Some(opacity),
            None => {}
        }
        match spec.scale {
            Some(Prop::Fixed(by)) => self.set_scale(own, by),
            Some(Prop::Reactive(by)) => motion.scale = Some(by),
            None => {}
        }
        match spec.rotation {
            Some(Prop::Fixed(radians)) => self.set_rotation(own, radians),
            Some(Prop::Reactive(radians)) => motion.rotation = Some(radians),
            None => {}
        }
        match spec.slide {
            Some(Prop::Fixed(by)) => self.set_slide(own, by),
            Some(Prop::Reactive(by)) => motion.slide = Some(by),
            None => {}
        }
        if let Some(by) = spec.stretch {
            motion.stretch = Some(Box::new(move || by.map(|side| side.get())));
        }
        if !motion.is_empty() {
            bindings.push(Binding::Motion(own, Rc::new(motion)));
        }
        own
    }

    fn add_handlers(&mut self, node: usize, handlers: Handlers) {
        if let Some(tap) = handlers.tap {
            self.taps.insert(node, tap);
        }
        if let Some(press) = handlers.press {
            self.presses.insert(node, press);
        }
        if let Some(hold) = handlers.long_press {
            self.holds.insert(node, hold);
        }
        if let Some(double) = handlers.double_tap {
            self.doubles.insert(node, double);
        }
        if let Some(step) = handlers.step {
            self.steps.insert(node, step);
        }
        if let Some(pan) = handlers.pan {
            self.pans.insert(node, pan);
        }
        if let Some(pinch) = handlers.pinch {
            self.pinches.insert(node, pinch);
        }
    }

    /// Gives a node the text its spec tells of, in a slot that is free or new.
    fn add_label(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        spec: TextSpec,
        bindings: &mut Vec<Binding>,
    ) {
        let (mut content, mut icon, mut spans) = (String::new(), None, None);
        match spec.content {
            Content::Words(Prop::Fixed(words)) => content = words,
            Content::Words(Prop::Reactive(words)) => bindings.push(Binding::Text(node, words)),
            Content::Icon(shown) => match *shown {
                Prop::Fixed(shown) => icon = Some(shown),
                Prop::Reactive(shown) => {
                    bindings.push(Binding::Icon(node, shown));
                    icon = Some(Icon::new(""));
                }
            },
            Content::Spans(shown) => spans = Some(*shown),
        }
        let color = match spec.color {
            Prop::Fixed(color) => color,
            Prop::Reactive(color) => {
                bindings.push(Binding::Ink(node, color));
                Rgba::TRANSPARENT
            }
        };
        let line_height = spec
            .line_height
            .unwrap_or_else(|| TextStyle::new(spec.size, color).line_height);
        let face = spec.face.map_or_else(FaceSpec::default, |face| *face);
        let written = [spec.size, line_height, face.letter_spacing];
        let style = TextStyle {
            family: face.font,
            weight: spec.weight,
            italic: spec.italic,
            align: spec.align,
            max_lines: spec.max_lines,
            tabular: face.tabular,
            ..scaled(TextStyle::new(spec.size, color), written, scale_now())
        };
        let layer = self.layer_in(scene, pane);
        let font = self.font;
        let text = (self.text).get_or_insert_with(|| text_system().with_family(font));
        let index = self.free_labels.pop().unwrap_or_else(|| {
            self.labels.push(None);
            self.labels.len() - 1
        });
        let label = self.labels[index].get_or_insert_with(|| Label {
            paragraph: Paragraph::new(style),
            content: String::new(),
            written,
            glyphs: Vec::new(),
            pictures: Vec::new(),
            rows: 0..0,
            shown_for: None,
            drawn_at: [0.0, 0.0],
            origin: [0.0, 0.0],
            frame: Rect::default(),
            layer,
            pane: None,
        });
        debug_assert!(label.glyphs.is_empty() && label.pictures.is_empty());
        match icon {
            Some(icon) => text.set_icon(&mut label.paragraph, icon, style),
            None => text.reset(&mut label.paragraph, &content, style),
        }
        (label.content, label.written) = (content, written);
        (label.layer, label.pane) = (layer, Some(pane));
        label.shown_for = None;
        self.hold(pane, Thing::Text(index));
        self.label_of[node] = Some(index);
        if let Some(spans) = spans {
            self.show_spans(node, spans, bindings);
        }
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
        let spacer = rows.spacer;
        let lift = (rows.heights.offset(shows, rows.gap) - self.panes[pane].base) as f32;
        hang(&mut row.layout);
        let height = if matches!(rows.heights, Heights::Measured(_)) {
            if matches!(row.layout.length(Side::Height), Length::Part(_)) {
                row.layout.set(Side::Height, Length::Auto);
            }
            None
        } else {
            let height = rows.heights.height(shows);
            row.layout.set(Side::Height, Length::Points(height));
            Some(height)
        };

        self.mounting = Some(scope);
        let node = self.add(scene, pane, row, Some(spacer), &mut bindings);
        self.mounting = None;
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
                key: None,
                was: None,
            });
            if rows.keys.is_some() {
                self.unnamed.push((pane, node, shows));
            }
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
        rows.pinned_for = None;
        let spacer = rows.spacer;
        let height = rows.heights.extent(rows.gap) as f32;
        self.set_layout_height(spacer, height);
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
        if let Some(region) = &mut self.panes[pane].region {
            region.settled |= !wanted;
            self.regions_dirty |= region.wanted != wanted;
            region.wanted = wanted;
        }
    }

    fn set_slide(&mut self, pane: usize, by: [f32; 2]) {
        if let Some(turn) = &mut self.panes[pane].turn
            && turn.slide != by
        {
            turn.slide = by;
            self.scroll_dirty = true;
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
        self.hide(wrapper, false);
        self.touch(child);
        Some(bindings)
    }

    /// Lets a region's content go.
    fn leave(&mut self, scene: &mut Scene, pane: usize, wanted: &mut Vec<Wanted>) {
        let Some(region) = &mut self.panes[pane].region else {
            return;
        };
        let Some((child, scope)) = region.mounted.take() else {
            return;
        };
        let wrapper = region.wrapper;
        let container = self.tree.parent(wrapper).unwrap_or(wrapper);
        self.part_with(scene, (child, scope), container, wanted);
        self.hide(wrapper, true);
        self.touch(wrapper);
        for layer in self.panes[pane].layers.take_rest() {
            self.pane_of_layer.remove(&layer);
            scene.remove_layer(layer);
        }
        self.panes[pane].sealed = false;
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
        let listed = listed.map(|(node, _)| *node);
        let nodes = keyed.fixed.iter().copied().chain(listed);
        self.tree.arrange(container, nodes);
        keyed.builders.clear();
        self.touch(container);
        self.layout_dirty = true;
    }

    /// Takes a node and what is in it out of the layout, or puts it back.
    fn hide(&mut self, node: usize, hidden: bool) {
        let style = *self.tree.style(node);
        self.set_layout_style(node, Style { hidden, ..style });
    }

    /// Takes a node and everything under it out of the layout, the scene and the host.
    fn remove(&mut self, scene: &mut Scene, root: usize) {
        self.tree.detach(root);
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            pending.extend(self.tree.children(node));
            if let Some(pane) = self.pane_of[node].take() {
                self.close_pane(scene, pane);
            }
            if let Some(pane) = self.moved_of[node].take() {
                self.close_pane(scene, pane);
            }
            let trim = self.trims.get(&node).map(|trim| trim.layer);
            let own = self.quads[node].take();
            if let Some((layer, quad)) = own {
                scene[layer].quads.remove(quad);
                self.by_quad.remove(&(layer, quad));
            }
            self.remove_picture(scene, node);
            if std::mem::take(&mut self.noted[node]) {
                self.forget(scene, node);
            }
            if let Some(layer) = own.map(|(layer, _)| layer).or(trim) {
                self.leave_layer(scene, layer);
            }
            if let Some(label) = self.label_of[node].take() {
                let label_ref = self.labels[label].as_mut().expect("mounted label");
                let layer = label_ref.layer;
                label_ref.leave(&mut scene[layer]);
                label_ref.pane = None;
                if label_ref.bytes() > VACANT_LABEL_BYTES {
                    self.labels[label] = None;
                }
                self.free_labels.push(label);
                self.leave_layer(scene, layer);
            }
            self.generations[node] = self.generations[node].wrapping_add(1);
            self.tree.remove(node);
            self.lifts[node] = 0.0;
            self.touched[node] = false;
            self.resized[node] = false;
            self.free_nodes.push(node);
            self.freed += 1;
        }
        self.layout_dirty = true;
    }

    /// Drops what few nodes have, of one that has some of it.
    fn forget(&mut self, scene: &mut Scene, node: usize) {
        self.remove_trim(scene, node);
        self.remove_field(scene, node);
        self.remove_guest(scene, node);
        self.access_specs.remove(&node);
        self.taps.remove(&node);
        self.presses.remove(&node);
        self.links.remove(&node);
        self.holds.remove(&node);
        self.doubles.remove(&node);
        self.steps.remove(&node);
        self.pans.remove(&node);
        self.pinches.remove(&node);
        self.shifts.remove(&node);
        self.passages.remove(&node);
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
        let stretch = self.panes[pane].stretch.take();
        let stretched = stretch.map(|stretch| stretch.layer);
        for layer in layers.iter().chain(stretched) {
            self.pane_of_layer.remove(&layer);
            scene.remove_layer(layer);
        }
        self.pane_order.retain(|listed| *listed != pane);
        self.glides.retain(|glide| glide.pane != pane);
        self.measured_panes.retain(|listed| *listed != pane);
        self.panes[pane] = Pane::new(None, 0);
        if let Some(motion) = self.motions.get_mut(pane) {
            *motion = None;
        }
        self.free_panes.push(pane);
        self.drop_drags_over(pane);
    }

    /// Unmounts the children whose keys left a keyed list, and asks for the ones that are new.
    fn settle_list(&mut self, scene: &mut Scene, pane: usize, wanted: &mut Vec<Wanted>) {
        let owner = self.panes[pane].owner;
        let Some(keyed) = &mut self.panes[pane].keyed else {
            return;
        };
        let Some(list) = &keyed.wanted else {
            return;
        };
        let comes = std::mem::replace(&mut keyed.settled, true);
        let kept: FxHashSet<u32> = list.iter().copied().collect();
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
                    comes,
                });
            }
        }
        wanted.push(Wanted::Arrange(pane));
        let container = keyed.container;
        for child in removed {
            self.part_with(scene, child, container, wanted);
        }
    }

    /// Trims lists that got shorter, and finds what `show` and `each` have to mount and unmount.
    fn settle_regions(&mut self, scene: &mut Scene, wanted: &mut Vec<Wanted>) {
        self.regions_dirty = false;
        let shrinking: Vec<_> = self
            .pane_order
            .iter()
            .copied()
            .filter(|&pane| self.panes[pane].rows.as_ref().is_some_and(|rows| rows.trim))
            .collect();
        for pane in shrinking {
            self.trim_rows(scene, pane, wanted);
        }
        self.settle_keys(scene, wanted);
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
                    comes: region.settled,
                }),
                (false, Some(_)) => leaving.push(index),
                _ => {}
            }
        }
        for pane in leaving {
            if self.pane_order.contains(&pane) {
                self.leave(scene, pane, wanted);
            }
        }
        for pane in &mut self.panes {
            if let Some(region) = &mut pane.region {
                region.settled = true;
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
        self.clear_departed(scene, wanted);
    }

    /// Finds the rows that lists have to show, and gives them the ones that went out of sight.
    fn settle_rows(&mut self, scene: &mut Scene, wanted: &mut Vec<Wanted>) {
        for at in 0..self.pane_order.len() {
            let index = self.pane_order[at];
            let Some(node) = self.panes[index].node else {
                continue;
            };
            let frame = self.frames[node];
            let (least, most) = self.reach_of(index, glide::REACH);
            let pane = &mut self.panes[index];
            let Some(rows) = &mut pane.rows else {
                continue;
            };
            rows.settled = true;
            if frame.h <= 0.0 || rows.heights.count() == 0 {
                continue;
            }
            let above = f64::from(self.frames[rows.spacer].y - frame.y);
            let (top, bottom) = (least - above, most - above + f64::from(frame.h));
            let (start, end) = rows.heights.visible(top, bottom, rows.gap);
            let at_top = |y: f64| rows.heights.visible(y, y, rows.gap).0;
            let topmost = (at_top(top), at_top(most - above));
            let last = end.saturating_add(OVERSCAN).min(rows.heights.count());
            let first = start.saturating_sub(OVERSCAN).min(last);
            let rebase = (pane.scrolled - pane.base).abs() > REBASE;
            let settled = (first, last) == rows.window && !rebase;
            rows.window = (first, last);
            if rebase {
                pane.base = rows.heights.offset(first, rows.gap);
                self.scroll_dirty = true;
            }
            self.settle_pins(index, topmost, wanted);
            if settled {
                continue;
            }
            let pane = &mut self.panes[index];
            let Some(rows) = &mut pane.rows else {
                continue;
            };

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
                        let row = &mut rows.mounted[slot];
                        (row.shows, row.key, row.was) = (shows, None, None);
                        self.renewed.push(row.node);
                        if rows.keys.is_some() {
                            self.unnamed.push((index, row.node, shows));
                        }
                        wanted.push(Wanted::Index(row.index, shows));
                        self.layout_dirty |= measured;
                    }
                    None => wanted.push(Wanted::Row {
                        pane: index,
                        index: shows,
                        build: Rc::clone(&rows.build),
                        owner: pane.owner,
                        pinned: false,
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
                self.set_layout_height(node, height);
            }
            if self.lifts[node] != lift {
                self.lifts[node] = lift;
                self.touch(node);
                self.lifted = true;
            }
        }
        self.row_scratch.placements = placements;
        let mut unpinned = std::mem::take(&mut self.row_scratch.unpinned);
        for node in unpinned.drain(..) {
            self.remove(scene, node);
        }
        self.row_scratch.unpinned = unpinned;
    }

    fn touch(&mut self, mut node: usize) {
        while !self.touched[node] {
            self.touched[node] = true;
            match self.tree.parent(node) {
                Some(parent) => node = parent,
                None => break,
            }
        }
    }

    fn set_layout_style(&mut self, node: usize, style: Style) {
        if *self.tree.style(node) != style {
            if let Some(pane) = self.pane_of[node]
                && let Some(rows) = &mut self.panes[pane].rows
                && rows.gap != style.gap.max(0.0)
            {
                rows.gap = style.gap.max(0.0);
                self.resize_spacer(pane);
            }
            self.tree.restyle(node, style);
            self.layout_dirty = true;
            self.touch(node);
        }
    }

    fn set_layout_height(&mut self, node: usize, height: f32) {
        let mut style = *self.tree.style(node);
        style.set(Side::Height, Length::Points(height));
        self.set_layout_style(node, style);
    }

    /// Lays every text out again as much larger than written as `scale` says.
    fn rescale_text(&mut self, scale: f32) {
        let Some(text) = self.text.as_mut() else {
            return;
        };
        let mut laid = Vec::new();
        for (node, label) in self.label_of.iter().enumerate() {
            let Some(label) = label.and_then(|label| self.labels[label].as_mut()) else {
                continue;
            };
            let style = scaled(label.paragraph.style(), label.written, scale);
            text.restyle(&mut label.paragraph, &label.content, style);
            label.shown_for = None;
            laid.push(node);
        }
        for node in laid {
            self.tree.mark(node);
            self.touch(node);
        }
        self.layout_dirty = true;
    }

    fn set_ink(&mut self, node: usize, color: Rgba) {
        let Some(label) = self.label_of[node] else {
            return;
        };
        let mounted = self.labels[label].as_mut().expect("mounted label");
        if mounted.paragraph.color() != color {
            mounted.paragraph.set_color(color);
            if mounted.paragraph.has_spans() {
                mounted.shown_for = None;
                return self.unlit.push(Thing::Text(label));
            }
            self.recolored.push(label);
        }
    }

    fn set_fill(&mut self, node: usize, color: Rgba) {
        if self.styles[node].fill != color {
            self.styles[node].fill = color;
            self.restyled.push(node);
        }
    }

    fn set_border(&mut self, node: usize, color: Rgba) {
        if !self.set_outer_border(node, color) && self.styles[node].border_color != color {
            self.styles[node].border_color = color;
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
                text.set_text(&mut label.paragraph, &label.content, &content);
            }
            label.content = content;
            self.layout_dirty = true;
            self.tree.mark(node);
            self.touch(node);
        }
    }

    fn set_icon(&mut self, node: usize, icon: Icon) {
        let label = self.label_of[node].and_then(|label| self.labels[label].as_mut());
        let (Some(label), Some(text)) = (label, self.text.as_mut()) else {
            return;
        };
        if label.paragraph.icon() != Some(icon) {
            let style = label.paragraph.style();
            text.set_icon(&mut label.paragraph, icon, style);
            self.layout_dirty = true;
            self.tree.mark(node);
            self.touch(node);
        }
    }

    fn flush(&mut self, scene: &mut Scene, width: f32, height: f32, scale: f32) -> usize {
        if self.panes.is_empty() {
            return 0;
        }
        self.compact_if_due(clock::now());
        let mut placed = 0;
        if self.layout_dirty || self.view != (width, height, scale) {
            let rescaled = self.view.2 != scale;
            self.still = self.view != (width, height, scale);
            self.revealing |= self.still;
            self.view = (width, height, scale);
            self.lifted = false;
            within(c"layout", || {
                loop {
                    self.layout_dirty = false;
                    self.lay_out(width, height);
                    self.measure_rows();
                    if !self.layout_dirty {
                        break;
                    }
                }
            });
            placed = within(c"place", || self.place(scene, scale, rescaled));
            self.still = false;
            self.scroll_dirty = true;
        } else if std::mem::take(&mut self.lifted) {
            placed = self.place(scene, scale, false);
        }
        if std::mem::take(&mut self.revealing) && self.focused.is_some() {
            self.reveal_caret();
        }
        let moved = std::mem::take(&mut self.scroll_dirty);
        if moved {
            self.place_panes(scene, scale);
        }
        if moved || !self.unlit.is_empty() || !self.glides.is_empty() {
            within(c"light", || self.light(scene, scale));
        }
        for label in self.recolored.drain(..) {
            let Some(label) = &self.labels[label] else {
                continue;
            };
            let glyphs = &mut scene[label.layer].glyphs;
            for glyph in &label.glyphs {
                if let Some(mut style) = glyphs.style(glyph.slot) {
                    style.color = label.paragraph.color();
                    glyphs.set_style(glyph.slot, style);
                }
            }
        }
        for node in self.restyled.drain(..) {
            if let Some((layer, quad)) = self.quads[node] {
                scene[layer].quads.set_style(quad, self.styles[node]);
            }
        }
        for node in std::mem::take(&mut self.retrimmed) {
            self.place_trim(scene, node, snap(self.frames[node], scale), scale);
        }
        for at in 0..self.reimaged.len() {
            self.light_thing(scene, Thing::Image(self.reimaged[at]), scale);
        }
        self.reimaged.clear();
        if self.is_due_to_sharpen(clock::now()) {
            self.sharpen(scene, scale);
        }
        self.take_decoded(scene, scale);
        self.place_fields(scene, scale);
        self.place_mark(scene, scale);
        placed
    }

    /// Whether the next flush has panes to place or may find some to.
    fn moves_panes(&self, width: f32, height: f32, scale: f32) -> bool {
        let resized = self.view != (width, height, scale);
        resized || self.layout_dirty || self.lifted || self.scroll_dirty || self.regions_dirty
    }

    fn extent(&self, node: usize, axis: Axis) -> f64 {
        let end = |child| {
            let [x, y, width, height] = self.tree.place(child);
            axis.component(x + width, y + height)
        };
        let end = self.tree.children(node).map(end).fold(0.0, f32::max);
        let [_, _, width, height] = self.tree.place(node);
        let [_, _, right, bottom] = self.tree.style(node).padding;
        let (padding, size) = (axis.component(right, bottom), axis.component(width, height));
        f64::from((end + padding - size).max(0.0))
    }

    /// Gives every pane's layers their offset, their clip, their fade and their transform.
    fn place_panes(&mut self, scene: &mut Scene, scale: f32) {
        let told = !self.baked.is_empty() || !self.glides.is_empty();
        for at in 0..self.pane_order.len() {
            let index = self.pane_order[at];
            if index == 0 {
                continue;
            }
            let viewport = self.settle_pane(index, scale, true);
            self.note_growth(index);
            let pane = &self.panes[index];
            let on_track = |layer: LayerId| scene[layer].track().is_some();
            let outer = self.panes[pane.parent].layers.first;
            let mut strayed = told && outer.is_some_and(on_track);
            for (layer, place) in pane.placed() {
                let there = &mut scene[layer];
                if told && there.track().is_some() {
                    strayed = there.placement() != place;
                    if !strayed {
                        continue;
                    }
                }
                there.place(place);
            }
            self.strayed |= strayed;
            if let (Some(thumb), Some(viewport)) = (&pane.indicator, viewport) {
                thumb.place(scene, pane, viewport, scale);
            }
        }
    }

    /// Works out where a pane is, on whole pixels when `at_rest`; for a scroll element, returns its box.
    fn settle_pane(&mut self, index: usize, scale: f32, at_rest: bool) -> Option<Rect> {
        let edge = |value: f64| match at_rest {
            true => ((value * f64::from(scale)).round() / f64::from(scale)) as f32,
            false => value as f32,
        };
        let outer = &self.panes[self.panes[index].parent];
        let (shift, outer_clip, outer_fade) = (outer.shift, outer.clip, outer.fade);
        let outer_transform = outer.transform;
        self.panes[index].fade = outer_fade * self.panes[index].opacity;
        let Some(node) = self.panes[index].node else {
            let turned = self.panes[index]
                .turn
                .map(|turn| (turn, self.frames[turn.node]));
            let stuck = self.panes[index].stick.and_then(|stick| self.stuck(stick));
            let pane = &mut self.panes[index];
            let [wide, tall] = turned.map_or([0.0, 0.0], |(turn, frame)| {
                [turn.slide[0] * frame.w, turn.slide[1] * frame.h]
            });
            let by = [pane.offset[0] + wide, pane.offset[1] + tall];
            pane.stray([by[0], by[1] + stuck.map_or(0.0, |(stuck, ..)| stuck)]);
            let [across, down] = by.map(|by| edge(f64::from(by)));
            pane.shift = match stuck {
                Some((_, from, away)) => [shift[0] + across, from + edge(f64::from(by[1]) + away)],
                None => [shift[0] + across, shift[1] + down],
            };
            pane.clip = outer_clip;
            pane.transform = match turned {
                Some((turn, frame)) => {
                    let pivot = [
                        frame.x + frame.w / 2.0 + pane.shift[0],
                        frame.y + frame.h / 2.0 + pane.shift[1],
                    ];
                    Transform::around(pivot, turn.scale, turn.radians).then(&outer_transform)
                }
                None => outer_transform,
            };
            self.settle_stretch(index, scale, at_rest);
            return None;
        };
        let ended = self.panes[index].extent;
        self.refresh_extent(index);
        let past = self.panes[index].scrolled.min(ended) - self.panes[index].extent;
        if past > 0.0 {
            self.fall_behind(index, past);
        }
        let frame = self.stretched_box(node, scale);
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
        let distance = edge(pane.scrolled - pane.base + pane.pull());
        pane.shift = match pane.axis {
            Axis::Horizontal => [shift[0] - distance, shift[1]],
            Axis::Vertical => [shift[0], shift[1] - distance],
        };
        let seen = outer_transform.bounds(shown);
        pane.clip = Some(outer_clip.map_or(seen, |outer| intersection(seen, outer)));
        pane.transform = outer_transform;
        Some(shown)
    }

    /// Works out how far a scroll element goes again, if its content was laid out since.
    fn refresh_extent(&mut self, index: usize) {
        if let Some(node) = self.panes[index].node
            && std::mem::take(&mut self.panes[index].stale)
        {
            self.panes[index].extent = self
                .measured_extent(index, node)
                .unwrap_or_else(|| self.extent(node, self.panes[index].axis));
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

    /// A point of the window as a pane's content sees it before it scrolls.
    fn unturned(&self, pane: usize, point: [f32; 2]) -> [f32; 2] {
        self.panes[pane].transform.invert(point).unwrap_or(point)
    }

    /// The innermost pane under the point with somewhere to scroll to and nothing painted over it.
    fn pane_at(&self, scene: &Scene, x: f32, y: f32) -> Option<usize> {
        let scrolls = |index: &usize| {
            let pane = &self.panes[*index];
            let seen = pane.fade > 0.0 && pane.clip.is_some_and(|clip| clip.contains(x, y));
            seen && pane.extent > 0.0 && !pane.departing
        };
        let mut panes = self.pane_order.iter().rev().copied().filter(scrolls);
        let Some(hit) = scene.hit_test(x, y) else {
            return panes.next();
        };
        let node = self.by_quad.get(&(hit.layer, hit.quad)).copied();
        let inside = |node: usize| self.pane_of[node].filter(scrolls);
        if let Some(pane) = self.ancestors(node).find_map(inside) {
            return Some(pane);
        }
        let height = |layer: LayerId| scene.order().iter().position(|id| *id == layer);
        let hit = height(hit.layer);
        panes.find(|pane| {
            let top = self.panes[*pane].layers.last();
            top.is_none_or(|top| height(top) > hit)
        })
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
        let glides = &self.glides;
        let moved = |(index, pane): (usize, &mut Pane)| {
            let position = pane.position.filter(|_| pane.published != pane.scrolled)?;
            if glides.iter().any(|glide| glide.pane == index) {
                return None;
            }
            pane.published = pane.scrolled;
            Some((position, pane.scrolled))
        };
        let panes = self.panes.iter_mut().enumerate();
        panes.filter_map(moved).collect()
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

    fn lay_out(&mut self, width: f32, height: f32) {
        let mut texts = Texts {
            label_of: &self.label_of,
            labels: &mut self.labels,
            text: self.text.as_mut(),
        };
        self.tree.compute(0, [width, height], &mut texts);
    }

    fn place(&mut self, scene: &mut Scene, scale: f32, everything: bool) -> usize {
        let mut placed = 0;
        let mut pending = std::mem::take(&mut self.pending);
        pending.extend(self.departing_nodes());
        pending.push(0);
        while let Some(node) = pending.pop() {
            let [x, y, w, h] = self.tree.place(node);
            let (parent, [x, y]) = match self.departing_from(node) {
                Some((container, place)) => (Some(container), place),
                None => (self.tree.parent(node), [x, y]),
            };
            let origin = parent.map_or(Rect::default(), |parent| self.frames[parent]);
            let frame = Rect::new(origin.x + x, origin.y + y + self.lifts[node], w, h);
            if !self.shifts.is_empty() {
                self.follow_place(scene, node, [x, y], frame);
            }
            let before = self.frames[node];
            let inherited = parent.is_some_and(|parent| self.resized[parent]);
            if !(everything || inherited || self.touched[node] || frame != before) {
                continue;
            }
            let first = pending.len();
            pending.extend(self.tree.children(node));
            pending[first..].reverse();
            placed += 1;
            self.frames[node] = frame;
            self.touched[node] = false;
            self.resized[node] = frame.w != before.w || frame.h != before.h;

            let rect = snap(frame, scale);
            if let Some((layer, quad)) = self.quads[node] {
                scene[layer].quads.set_rect(quad, rect);
            }
            if self.noted[node] {
                self.place_trim(scene, node, rect, scale);
                self.place_guest(scene, node, scale);
            }
            if let Some(label) = self.label_of[node] {
                let [left, top, right, bottom] = self.tree.style(node).padding;
                let content = Rect::new(
                    frame.x + left,
                    frame.y + top,
                    (frame.w - left - right).max(0.0),
                    (frame.h - top - bottom).max(0.0),
                );
                self.place_label(label, content, scale);
                self.place_thing(scene, Thing::Text(label), scale);
            }
            if self.picture_of[node].is_some() {
                self.place_thing(scene, Thing::Image(node), scale);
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
        self.renewed.clear();
        placed
    }

    /// Gives a text its box, on whole pixels, and breaks it into rows there.
    fn place_label(&mut self, label: usize, frame: Rect, scale: f32) {
        let label = self.labels[label].as_mut().expect("mounted label");
        label.origin = [frame.x, frame.y].map(|side| (side * scale).round() / scale);
        label.frame = frame;
        if let Some(text) = &mut self.text
            && frame.w > 0.0
            && frame.h > 0.0
        {
            text.set_width(&mut label.paragraph, Some(frame.w));
        }
    }

    /// Puts something that got its place in the scene, now or once it is known what is in sight.
    fn place_thing(&mut self, scene: &mut Scene, thing: Thing, scale: f32) {
        match self.shows_all(self.pane_with(thing)) {
            true => self.light_thing(scene, thing, scale),
            false => self.unlit.push(thing),
        }
    }

    /// The nearest of `node` and its ancestors that has a handler in `handlers`.
    fn handling<H>(&self, mut node: usize, handlers: &FxHashMap<usize, H>) -> Option<NodeRef> {
        loop {
            if handlers.contains_key(&node) {
                return Some(self.node_ref(node));
            }
            node = self.tree.parent(node)?;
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

/// A text system that asks the platform for fallback fonts and for color glyphs it cannot read.
fn text_system() -> TextSystem {
    let text = TextSystem::new().with_platform(aratu_shell::text_platform());
    text.with_picture_decoder(|png, [width, height]| {
        aratu_image::decode(png, aratu_image::Size::Covering(width, height), None).ok()
    })
}

fn intersection(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let right = (a.x + a.w).min(b.x + b.w);
    let bottom = (a.y + a.h).min(b.y + b.h);
    Rect::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
}

/// Rounds the edges of the box to the nearest physical pixel, but for one as thin as a line, which
/// is as thick wherever it ends.
fn snap(frame: Rect, scale: f32) -> Rect {
    let edge = |value: f32| (value * scale).round() / scale;
    let side = |from: f32, length: f32| {
        let (start, end, pixels) = (edge(from), edge(from + length), length * scale);
        match pixels > 0.0 && pixels < LINE {
            true => {
                let thick = pixels.round().max(1.0) / scale;
                (end - thick, thick)
            }
            false => (start, end - start),
        }
    };
    let ((x, w), (y, h)) = (side(frame.x, frame.w), side(frame.y, frame.h));
    Rect { x, y, w, h }
}

pub(crate) fn mount(scene: &mut Scene, root: Element) {
    let bindings = with(|host| {
        let mut bindings = Vec::new();
        let (font, waker) = (host.font, host.pictures.waker.take());
        *host = Host::default();
        (host.font, host.pictures.waker) = (font, waker);
        host.open_pane(scene, None, 0);
        host.layout_dirty = true;
        host.add(scene, 0, root, None, &mut bindings);
        bindings
    });
    bind(bindings);
}

/// Starts the effects that keep nodes up to date, outside the host, which they come back into.
fn bind(bindings: Vec<Binding>) {
    for binding in bindings {
        match binding {
            Binding::Layout(node, restyle) => effect(move || {
                let mut style = with(|host| *host.tree.style(node));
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
            Binding::Icon(node, icon) => effect(move || {
                let icon = icon();
                with(|host| host.set_icon(node, icon));
            }),
            Binding::Spans(node, spans) => effect(move || {
                let spans = spans();
                with(|host| host.set_spans(node, spans));
            }),
            Binding::Image(node, source) => effect(move || {
                let source = source();
                with(|host| host.set_image(node, source));
            }),
            Binding::Field(node, read) => effect(move || {
                let text = read();
                with(|host| host.field_value(node, text));
            }),
            Binding::FieldInk(node, inks) => effect(move || {
                let ink = inks();
                with(|host| host.field_ink(node, ink));
            }),
            Binding::Border(node, colors) => effect(move || {
                let color = colors();
                with(|host| host.set_border(node, color));
            }),
            Binding::Edge(node, at, colors) => effect(move || {
                let color = colors();
                with(|host| host.set_edge(node, at, color));
            }),
            Binding::Gradient(node, read) => effect(move || {
                let gradient = read();
                with(|host| host.set_gradient(node, gradient));
            }),
            Binding::Shadow(node, read) => effect(move || {
                let shadow = read();
                with(|host| host.set_shadow(node, shadow));
            }),
            Binding::Focus(node, focused) => effect(move || {
                let wanted = focused.get();
                with(|host| host.want_focus(node, wanted));
            }),
            Binding::Rows(pane, read, keys) => effect(move || {
                let heights = read.as_ref().map(|read| read());
                match (&keys, heights) {
                    (Some(keys), heights) => keys::follow(pane, heights, keys),
                    (None, Some(heights)) => with(|host| host.set_heights(pane, heights)),
                    (None, None) => {}
                }
            }),
            Binding::Position(pane, position) => {
                let tie = effect(move || {
                    let to = position.get();
                    with(|host| {
                        host.end_glide(pane);
                        host.scroll_to(pane, to);
                    });
                });
                with(|host| host.panes[pane].tie = Some(tie));
                tie
            }
            Binding::Shown(pane, when) => effect(move || {
                let wanted = when();
                with(|host| host.want(pane, wanted));
            }),
            Binding::Each(pane, mut list) => effect(move || {
                let list = list();
                with(|host| host.want_list(pane, list));
            }),
            Binding::Motion(pane, motion) => {
                let moving = Rc::clone(&motion);
                let effect = effect(move || {
                    let pose = moving.read();
                    with(|host| host.pose(pane, &pose));
                });
                with(|host| host.keep_motion(pane, effect, motion));
                effect
            }
        };
    }
}

/// What system UI covers at each edge of the view; a property that reads it follows the view.
pub fn safe_area() -> Insets {
    SAFE_AREA.with(|area| area.get())
}

/// Where the app stands: in front, in sight but not taking input, or out of sight. Reactive.
pub fn life() -> Life {
    LIFE.with(|life| life.get())
}

/// Whether the system shows things light or dark; a property that reads it follows the system.
pub fn appearance() -> Appearance {
    APPEARANCE.with(|appearance| appearance.get())
}

/// How much larger than written text is, as the user asks the system; texts follow by themselves.
pub fn text_scale() -> f32 {
    TEXT_SCALE.with(|scale| scale.get())
}

/// The scale texts are made at now, which nothing that makes them follows by reading it.
fn scale_now() -> f32 {
    TEXT_SCALE.with(|scale| untrack(|| scale.get()))
}

/// The fonts of the texts that ask for none, told before the first of them is mounted.
pub(crate) fn set_font(font: Option<&'static FontFamily>) {
    with(|host| host.font = font);
}

pub(crate) fn set_text_scale(now: f32) {
    TEXT_SCALE.with(|scale| {
        if untrack(|| scale.get()) != now {
            with(|host| host.rescale_text(now));
            scale.set(now);
        }
    });
}

pub(crate) fn set_appearance(now: Appearance) {
    APPEARANCE.with(|appearance| {
        if untrack(|| appearance.get()) != now {
            appearance.set(now);
        }
    });
}

/// The app came to stand somewhere else; out of sight, it lets go of what it can make again.
pub(crate) fn set_life(scene: &mut Scene, now: Life) {
    LIFE.with(|life| {
        if untrack(|| life.get()) != now {
            life.set(now);
        }
    });
    if now == Life::Hidden {
        let_go(scene);
    }
}

/// Lets go of what can be made again: the images no element shows.
pub(crate) fn let_go(scene: &mut Scene) {
    with(|host| host.let_go_of_spares(scene));
}

/// A finger that touches a point for a moment.
#[cfg(test)]
pub(crate) fn press(scene: &mut Scene, x: f32, y: f32) -> bool {
    pointer_down(scene, x, y, true, 0.0);
    pointer_up(scene, x, y, 0.1).field
}

/// Takes the focus away from the field that has it.
pub(crate) fn leave_field() {
    with(Host::leave_field);
}

pub(crate) fn key(key: Key, modifiers: Modifiers) {
    if key == Key::Character('v') && modifiers.command {
        if let Some(pasted) = aratu_shell::clipboard::read() {
            type_text(&pasted);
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

/// Writes what an edit changed and runs its submit, outside the host, as both run the app's code.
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

/// The views of the system's that came, by their numbers, and the numbers of the ones that left.
pub(crate) fn guest_news() -> Vec<(u32, Option<NativeView>)> {
    with(Host::guest_news)
}

/// Whose view takes what is done at a point of the window, and the point from its corner.
pub(crate) fn guest_at(scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
    with(|host| host.guest_at(scene, x, y))
}

/// Where what is done goes to each view, by their numbers.
pub(crate) fn guest_reaches(scene: &Scene) -> Vec<(u32, Reach)> {
    with(|host| host.guest_reaches(scene))
}

/// What assistive technologies may read now.
pub(crate) fn access() -> Vec<Access> {
    with(|host| host.access())
}

/// Does what an assistive technology asks of an element; a tap runs the app's code.
pub(crate) fn assist(id: u64, action: AccessAction) {
    let (target, link) = LinkRef::from_id(id);
    match action {
        AccessAction::Activate if link.is_some() => link.into_iter().for_each(tap_link),
        AccessAction::Activate => {
            if with(|host| host.activate(target)) {
                tap(target);
            }
        }
        AccessAction::PageBack => with(|host| host.turn_page(target, false)),
        AccessAction::PageOn => with(|host| host.turn_page(target, true)),
        AccessAction::Reveal => with(|host| host.reveal(target)),
        AccessAction::Step(up) => {
            if with(|host| host.holds(target) && !host.is_off(target.node)) {
                gestures::call(target, |host| &mut host.steps, |step| step(up));
            }
        }
        AccessAction::Mark { color, width } => with(|host| host.mark(target, color, width)),
        AccessAction::Write(text) => {
            let edited = with(|host| host.write_field(target, &text));
            finish(edited);
        }
    }
}

/// The caret of the focused field, in the window, and when it next blinks.
pub(crate) fn caret() -> (Option<[f32; 4]>, Option<Instant>) {
    with(|host| (host.caret_area(), host.next_blink(clock::now())))
}

/// Whether a field was focused by other than a touch, which wants the keyboard then.
pub(crate) fn take_summons() -> bool {
    with(|host| std::mem::take(&mut host.summons))
}

/// Says that another screen came in, for assistive technologies to go to.
pub(crate) fn screen_came() {
    with(|host| host.came = true);
}

/// Whether another screen came in since the last time this was asked.
pub(crate) fn take_screen() -> bool {
    with(|host| std::mem::take(&mut host.came))
}

/// Moves on whenever a field, or which one has the focus, may have changed.
pub(crate) fn fields_revision() -> u64 {
    with(|host| host.fields_revision)
}

pub(crate) fn text_input() -> Option<TextInput> {
    with(|host| host.text_input())
}

/// Where the platform's menu for the text goes, while one is wanted.
pub(crate) fn menu() -> Option<[f32; 4]> {
    with(|host| host.menu_area())
}

pub(crate) fn close_menu() {
    with(Host::close_menu);
}

/// When what a pointer selects goes on by itself, as it rests at an edge.
pub(crate) fn pull_due() -> Option<Instant> {
    with(|host| host.pull_due())
}

pub(crate) fn pull_on(now: Instant) {
    with(|host| host.pull_on(now));
}

/// Where a caret at a byte of the only field is, in the window.
#[cfg(test)]
pub(crate) fn caret_at(byte: usize) -> Rect {
    with(|host| {
        let node = *host.fields.keys().next().expect("a field");
        let (layer, line) = host.line_at(node, byte.into()).expect("its text");
        host.shown_rect(host.pane_of_layer[&layer], line)
    })
}

#[cfg(test)]
pub(crate) fn set_manner(manner: Manner) {
    with(|host| host.handles.manner = manner);
}

/// Who decoders wake when an image is ready to be shown.
pub(crate) fn set_waker(waker: Waker) {
    with(|host| host.pictures.waker = Some(waker));
}

pub(crate) fn set_safe_area(insets: Insets) {
    SAFE_AREA.with(|area| {
        if untrack(|| area.get()) != insets {
            area.set(insets);
            with(|host| {
                (host.covered, host.revealing) = (insets.bottom, true);
                host.blink_from = clock::now();
            });
        }
    });
}

/// Applies what changed to the scene and returns how many nodes had to be placed again.
pub(crate) fn flush(scene: &mut Scene, width: f32, height: f32, scale: f32) -> usize {
    publish();
    if is_told() && with(|host| host.moves_panes(width, height, scale)) {
        thaw();
        with(|host| host.restless = RESTLESS);
    }
    let mut placed = 0;
    loop {
        while with(|host| host.regions_dirty) {
            mount_wanted(scene, |host, scene, wanted| {
                host.settle_regions(scene, wanted)
            });
        }
        placed += with(|host| host.flush(scene, width, height, scale));
        if !recycle(scene) {
            break;
        }
    }
    name_rows();
    let (mut shifted, coming) = with(|host| {
        host.set_off_rows();
        let shifted = std::mem::take(&mut host.shifted);
        (shifted, std::mem::take(&mut host.coming))
    });
    shifted.extend(laggards());
    if !(shifted.is_empty() && coming.is_empty()) {
        spring_back(&shifted);
        come_in(coming);
        placed += with(|host| host.flush(scene, width, height, scale));
    }
    if with(|host| std::mem::take(&mut host.strayed)) {
        thaw();
        placed += with(|host| host.flush(scene, width, height, scale));
    }
    if publish() {
        placed += with(|host| host.flush(scene, width, height, scale));
    }
    with(|host| host.fade_thumbs(scene, clock::now()));
    placed
}

/// Gives the lists the rows their boxes show now; `true` when something is still to be placed.
fn recycle(scene: &mut Scene) -> bool {
    let changed = mount_wanted(scene, |host, scene, wanted| host.settle_rows(scene, wanted));
    let unsettled = |host: &mut Host| host.lifted || host.layout_dirty || host.regions_dirty;
    changed || with(unsettled)
}

/// Does what the host finds wanted, outside of it, as it runs the app's code; `true` for something.
fn mount_wanted(
    scene: &mut Scene,
    find: impl FnOnce(&mut Host, &mut Scene, &mut Vec<Wanted>),
) -> bool {
    let mut wanted = with(|host| {
        let mut wanted = std::mem::take(&mut host.row_scratch.wanted);
        find(host, scene, &mut wanted);
        wanted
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
                pinned,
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
                let bindings = with(|host| match pinned {
                    true => host.add_pin(scene, pane, row, shown, index, scope),
                    false => host.add_row(scene, pane, row, shown, index, scope),
                });
                scope.run(|| bind(bindings));
            }
            Wanted::Enter {
                pane,
                build,
                owner,
                comes,
            } => {
                let (content, element) = match owner {
                    Some(owner) => owner.run(|| scope(|| build())),
                    None => unowned(|| scope(|| build())),
                };
                let passage = element.passage().filter(|_| comes);
                match with(|host| host.enter(scene, pane, element, content)) {
                    Some(bindings) => come(passage, || content.run(|| bind(bindings))),
                    None => content.dispose(),
                }
            }
            Wanted::Leave(content) => content.dispose(),
            Wanted::Depart(Passage { away, model }, node) => {
                spring_then(away, 1.0, None, model, move || {
                    with(|host| host.depart(node));
                });
            }
            Wanted::Insert {
                pane,
                id,
                build,
                owner,
                comes,
            } => {
                let (content, element) = match owner {
                    Some(owner) => owner.run(|| scope(build)),
                    None => unowned(|| scope(build)),
                };
                let passage = element.passage().filter(|_| comes);
                let bindings = with(|host| host.insert(scene, pane, id, element, content));
                come(passage, || content.run(|| bind(bindings)));
            }
            Wanted::Arrange(pane) => with(|host| host.arrange(pane)),
        }
    }
    with(|host| {
        if wanted.capacity() > host.row_scratch.wanted.capacity() {
            host.row_scratch.wanted = wanted;
        }
    });
    changed
}

/// Mounts content away from its place, and sends it there.
fn come(passage: Option<Passage>, mount: impl FnOnce()) {
    if let Some(Passage { away, .. }) = passage {
        away.set(1.0);
    }
    mount();
    if let Some(Passage { away, model }) = passage {
        spring(away, 0.0, model);
    }
}

/// Writes the signals of the panes that scrolled and of the focus, outside the host.
fn publish() -> bool {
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

/// When a scroll element the scene takes along needs rows mounted, or comes to rest.
pub(crate) fn glide_due() -> Option<Instant> {
    with(|host| host.glide_due(clock::now()))
}

/// When a scroll indicator has been in sight for long enough.
pub(crate) fn thumb_due() -> Option<Instant> {
    with(|host| host.thumb_due())
}

/// When the slots of what left are given back, once most have stayed free for a while.
pub(crate) fn compact_due() -> Option<Instant> {
    with(|host| host.compact_due())
}

/// When the images of an element that came to rest grown, or back, are made for its size.
pub(crate) fn sharpen_due() -> Option<Instant> {
    let at = with(|host| host.sharpen_at)?;
    Some(animation::baked_until().map_or(at, |until| at.max(until)))
}

/// Whether elements mounted from now on, on this thread, leave what is out of sight out of the scene.
#[cfg(test)]
pub(crate) fn set_culling(on: bool) {
    light::CULLING.set(on);
}

/// Scrolls what is in each field back to its start, as it is in one just mounted.
#[cfg(test)]
pub(crate) fn rewind_fields() {
    with(Host::rewind_fields);
}

#[cfg(test)]
pub(crate) fn show_thumbs() {
    with(Host::show_thumbs);
}

/// Makes what grown panes show for their size now, as it is once they have rested a while.
#[cfg(test)]
pub(crate) fn sharpen_now(scene: &mut Scene) {
    with(|host| {
        if host.sharpen_at.is_some() {
            host.sharpen(scene, host.view.2);
        }
    });
}

/// Fades the scroll indicators as if some time had passed since the last flush.
#[cfg(test)]
pub(crate) fn fade_thumbs_after(scene: &mut Scene, wait: std::time::Duration) {
    with(|host| host.fade_thumbs(scene, clock::now() + wait));
}

/// Throws the scroll element tied to `position`, at points a second, as a finger would.
pub fn fling(position: Signal<f64>, speed: f32) {
    thaw();
    with(|host| {
        let tied = |pane: &&mut Pane| pane.position == Some(position);
        if let Some(pane) = host.panes.iter_mut().find(tied) {
            pane.momentum.start(speed);
            pane.released_at = Some(f64::INFINITY);
        }
    });
}

/// Moves what is coasting by `dt` seconds, whatever the time is.
pub(crate) fn coast_for(dt: f32) -> bool {
    with(|host| host.coast(dt, None))
}

#[cfg(test)]
pub(crate) fn coast(dt: f32) -> bool {
    coast_for(dt)
}

/// The size of the view the last flush was for, and its pixels in a point.
#[cfg(test)]
pub(crate) fn view() -> (f32, f32, f32) {
    with(|host| host.view)
}

#[cfg(test)]
pub(crate) fn pass(by: std::time::Duration) {
    with(|host| host.pass(by));
}

#[cfg(test)]
pub(crate) fn bare_for(wait: std::time::Duration) -> usize {
    with(|host| host.bare_for(wait))
}

/// Forgets everything that was mounted.
pub(crate) fn reset() {
    with(|host| *host = Host::default());
}

#[cfg(test)]
mod retention;
