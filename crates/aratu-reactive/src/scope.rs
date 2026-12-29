use std::rc::Rc;

use crate::effect::Effect;
use crate::runtime;
use crate::runtime::nodes::{Kind, NodeId};
use crate::signal::Signal;

/// Owns everything created inside it; disposing it disposes signals, memos and effects.
#[derive(Clone, Copy)]
pub struct Scope {
    id: NodeId,
}

impl Scope {
    /// Returns a number that `from_id` turns back into the scope, to pass it through another language.
    pub fn id(self) -> u64 {
        self.id.to_bits()
    }

    /// Returns the scope with a number that `id` gave. One that was disposed stays disposed.
    pub fn from_id(id: u64) -> Self {
        Self {
            id: NodeId::from_bits(id),
        }
    }

    pub fn run<R>(self, f: impl FnOnce() -> R) -> R {
        runtime::scoped(self.id, f)
    }

    pub fn dispose(self) {
        runtime::dispose(self.id);
    }

    /// Whether the signal was made in the scope, or in one inside of it.
    #[doc(hidden)]
    pub fn holds<T: 'static>(self, signal: Signal<T>) -> bool {
        runtime::is_inside(NodeId::from_bits(signal.id()), self.id)
    }

    /// Disposes the scope without a call of `on_cleanup`, as nothing is called when a process ends.
    #[doc(hidden)]
    pub fn abandon(self) {
        runtime::abandon(self.id);
    }

    /// Stops the effects and memos of the scope, except `kept`, without disposing them.
    pub fn freeze(self, kept: &[Effect]) {
        let kept: Vec<NodeId> = kept.iter().map(|effect| effect.id).collect();
        runtime::freeze(self.id, &kept);
    }
}

/// Runs `f` in a scope of its own, inside the current one, and returns it with what `f` returned.
pub fn scope<R>(f: impl FnOnce() -> R) -> (Scope, R) {
    let id = runtime::create(Kind::Scope, None, None);
    let result = runtime::scoped(id, f);
    (Scope { id }, result)
}

/// Returns the current owner, to create more in it later.
pub fn owner() -> Option<Scope> {
    runtime::owner().map(|id| Scope { id })
}

/// Runs `f` when the current effect or scope runs again or is disposed. A phone may end an app and
/// call nothing, so save what has to stay when it changes.
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    runtime::on_cleanup(f);
}

/// Makes `value` available through `context` to this scope and the ones inside it.
pub fn provide<T: 'static>(value: T) {
    runtime::provide(value);
}

/// Returns the value of this type provided by the nearest enclosing scope. A handler, as of a tap,
/// has none around it: ask for the value before, as the element is described.
pub fn context<T: 'static>() -> Option<Rc<T>> {
    runtime::context()
}
