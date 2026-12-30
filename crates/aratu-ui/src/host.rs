//! The mounted screen, in columns indexed by node.

pub(crate) mod access;
pub(crate) mod another_item;
pub(crate) mod baking;
mod bindings;
mod box_stretch;
mod boxes;
pub(crate) mod by_node;
mod carrying;
pub(crate) mod cells;
mod clips;
mod columns;
pub(crate) mod compact;
pub(crate) mod coordinates;
mod culling;
pub(crate) mod detail;
pub(crate) mod drafts;
mod dynamic;
pub(crate) mod edge_watch;
pub(crate) mod edits;
mod elastic;
mod end_anchor;
mod end_lag;
pub(crate) mod environment;
mod exits;
mod few;
pub(crate) mod fields;
mod flights;
mod fling;
mod floats;
pub(crate) mod flush;
mod focus_ring;
pub(crate) mod gestures;
pub(crate) mod glide;
pub(crate) mod handles;
pub(crate) mod indicator;
pub(crate) mod inspector;
pub(crate) mod kept;
pub(crate) mod keyboard;
mod keyed_rows;
pub(crate) mod labels;
pub(crate) mod layout_animation;
pub(crate) mod less_motion;
mod links;
pub(crate) mod look_ahead;
pub(crate) mod masks;
mod measure;
#[cfg(test)]
pub(crate) mod memory;
mod mirror;
mod momentum;
pub(crate) mod mounting;
mod moving;
pub(crate) mod native_views;
pub(crate) mod nodes;
mod overlays;
mod pane_order;
mod panes;
pub(crate) mod pictures;
pub(crate) mod pinches;
pub(crate) mod pinned;
pub(crate) mod places;
mod pull;
pub(crate) mod quad_owners;
pub(crate) mod rest;
#[cfg(test)]
mod retention;
mod reveal;
mod row_anchor;
mod row_kinds;
pub(crate) mod row_places;
mod rows;
pub(crate) mod scrollers_around;
pub(crate) mod scrolling;
mod shadows;
mod shared_elements;
pub(crate) mod sight;
pub(crate) mod sketches;
pub(crate) mod stops;
pub(crate) mod templates;
#[cfg(test)]
pub(crate) mod testing;
pub(crate) mod text_grounds;
pub(crate) mod text_input;
mod travel;
mod way;
pub(crate) mod way_to_show;
pub(crate) mod wishes;

use std::cell::RefCell;

use access::AccessibilityState;
use aratu_shell::Waker;
use baking::Motions;
use boxes::Boxes;
use drafts::Drafts;
use edits::Edits;
use exits::Exits;
use fields::Fields;
use floats::Floats;
use flush::PendingWork;
use gestures::Pointers;
use gestures::handlers::GestureHandlers;
use kept::KeptTexts;
use labels::Labels;
use look_ahead::LookAhead;
use masks::Masks;
use mirror::Mirror;
use native_views::NativeViews;
use nodes::Nodes;
use overlays::AppOverlays;
use panes::Panes;
use pictures::Pictures;
use rest::Rest;
use rows::Lists;
use shared_elements::SharedElements;

#[cfg(feature = "hosted")]
use crate::apps::Kept;

// In this order in memory: one instruction reads a byte of the first 4,096, and other parts need two.
#[derive(Default)]
#[repr(C)]
pub(crate) struct Host {
    rest: Rest,
    view: (f32, f32, f32),
    pending: PendingWork,
    mirror: Mirror,
    look: LookAhead,
    motions: Motions,
    panes: Panes,
    nodes: Nodes,
    lists: Lists,
    exits: Exits,
    fields: Fields,
    boxes: Boxes,
    masks: Masks,
    floats: Floats,
    overlays: AppOverlays,
    shared: SharedElements,
    native_views: NativeViews,
    pointers: Pointers,
    accessibility: AccessibilityState,
    waker: Option<Waker>,
    drafts: Drafts,
    pictures: Pictures,
    handlers: GestureHandlers,
    edits: Edits,
    labels: Labels,
    kept: KeptTexts,
}

thread_local! {
    static HOST: RefCell<Host> = RefCell::new(Host::default());
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept, first_generation: u32) {
    let mut own = Host::default();
    own.nodes.floor = first_generation;
    kept.ref_cell(&HOST, own);
}

fn with<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    HOST.with_borrow_mut(|host| {
        if host.rest.holds {
            host.end_rest();
        }
        f(host)
    })
}

// For what a flush has nothing to do with.
fn keeping_rest<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    HOST.with_borrow_mut(f)
}

fn read<R>(f: impl FnOnce(&Host) -> R) -> R {
    HOST.with_borrow(f)
}
