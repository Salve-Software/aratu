pub(crate) mod access;
pub(crate) mod baking;
mod bindings;
pub(crate) mod compact;
pub(crate) mod detail;
mod elastic;
mod ending;
pub(crate) mod fields;
#[cfg(any(target_os = "android", test))]
mod fling;
pub(crate) mod gestures;
pub(crate) mod glide;
pub(crate) mod guests;
pub(crate) mod handles;
#[cfg(test)]
pub(crate) mod held;
pub(crate) mod indicator;
mod keys;
mod labels;
mod light;
mod links;
mod mark;
mod measure;
mod momentum;
pub(crate) mod mounting;
mod nodes;
mod panes;
mod passage;
pub(crate) mod pictures;
pub(crate) mod pinches;
mod pinned;
pub(crate) mod placing;
mod regions;
#[cfg(test)]
mod retention;
mod reveal;
mod rows;
pub(crate) mod scrolling;
pub(crate) mod shift;
mod space;
mod stretch;
pub(crate) mod surroundings;
#[cfg(test)]
pub(crate) mod testing;
mod trim;
pub(crate) mod writing;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use aratu_layout::Tree;
use aratu_reactive::{Effect, Scope, Signal};
use aratu_scene::{LayerId, QuadId, QuadStyle, Rect};
use aratu_text::{Emitted, FontFamily, TextSystem};
use rustc_hash::FxHashMap;

use crate::clock;
use crate::element::AccessSpec;
use crate::transition::Passage;
use bindings::Motion;
use ending::Sprung;
use fields::Field;
use gestures::{DoubleTap, Finger, PanSpec, Press, Presses, Step, Tap};
use glide::Glide;
use guests::Guests;
use handles::Handles;
use labels::Label;
use light::Thing;
use links::Link;
use mark::Mark;
use panes::Pane;
use passage::Departing;
use pictures::Pictures;
use pinches::{PinchHandler, Pinching};
use rows::RowScratch;
use shift::{Aside, Shifting};
use trim::Trim;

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
    static HOST: RefCell<Host> = RefCell::new(Host::default());
}

fn with<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    HOST.with_borrow_mut(f)
}
