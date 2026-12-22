//! Code that runs again once what it read changes.

use crate::runtime;
use crate::runtime::Computed;
use crate::runtime::nodes::{Kind, NodeId};

/// Code that runs again whenever something it read changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    pub(super) id: NodeId,
}

impl Effect {
    pub fn dispose(self) {
        runtime::dispose(self.id);
    }
}

pub fn effect(mut f: impl FnMut() + 'static) -> Effect {
    let compute = Box::new(move |_| {
        f();
        Computed {
            value: None,
            changed: false,
        }
    });
    let id = runtime::create(Kind::Effect, None, Some(compute));
    runtime::run_now(id);
    Effect { id }
}
