//! Who owns what is created, and what an owner lends to what is in it.

use std::rc::Rc;

use crate::effect::Effect;
use crate::runtime;
use crate::runtime::nodes::{Kind, NodeId};

/// Owner of everything created inside it; disposing it disposes signals, memos and effects.
#[derive(Clone, Copy)]
pub struct Scope {
    id: NodeId,
}

impl Scope {
    pub fn run<R>(self, f: impl FnOnce() -> R) -> R {
        runtime::scoped(self.id, f)
    }

    pub fn dispose(self) {
        runtime::dispose(self.id);
    }

    /// Has the effects and memos in the scope, but for the ones `kept`, never run again; what they
    /// made and the signals stay as they are until it is disposed of.
    pub fn still(self, kept: &[Effect]) {
        let kept: Vec<NodeId> = kept.iter().map(|effect| effect.id).collect();
        runtime::still(self.id, &kept);
    }
}

pub fn scope<R>(f: impl FnOnce() -> R) -> (Scope, R) {
    let id = runtime::create(Kind::Scope, None, None);
    let result = runtime::scoped(id, f);
    (Scope { id }, result)
}

/// The scope or the effect that what is created here goes with, to create more in it later.
pub fn owner() -> Option<Scope> {
    runtime::owner().map(|id| Scope { id })
}

/// Runs `f` when the current effect or scope is rerun or disposed.
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    runtime::on_cleanup(f);
}

/// Makes `value` what `context` finds here and in every scope and effect inside this one.
pub fn provide<T: 'static>(value: T) {
    runtime::provide(value);
}

/// The value of this type provided nearest to here, going out from scope to scope.
pub fn context<T: 'static>() -> Option<Rc<T>> {
    runtime::context()
}
