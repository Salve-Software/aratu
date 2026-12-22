//! The mounted screen, in columns indexed by node.

pub(crate) mod access;
pub(crate) mod baking;
mod bindings;
mod boxes;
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
pub(crate) mod writing;

use std::cell::RefCell;

use access::AccessibilityState;
use baking::Motions;
use boxes::Boxes;
use fields::Fields;
use gestures::Pointers;
use gestures::listeners::GestureHandlers;
use guests::Guests;
use labels::Labels;
use nodes::Nodes;
use panes::Panes;
use passage::Exits;
use pictures::Pictures;
use placing::PendingWork;
use rows::Lists;

#[derive(Default)]
pub(crate) struct Host {
    nodes: Nodes,
    boxes: Boxes,
    labels: Labels,
    pictures: Pictures,
    guests: Guests,
    panes: Panes,
    motions: Motions,
    lists: Lists,
    exits: Exits,
    fields: Fields,
    handlers: GestureHandlers,
    pointers: Pointers,
    accessibility: AccessibilityState,
    pending: PendingWork,
    view: (f32, f32, f32),
}

thread_local! {
    static HOST: RefCell<Host> = RefCell::new(Host::default());
}

fn with<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    HOST.with_borrow_mut(f)
}
