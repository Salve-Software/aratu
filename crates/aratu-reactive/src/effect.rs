use crate::runtime;
use crate::runtime::nodes::{Kind, NodeId};

/// Code that runs again whenever something it read changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    pub(super) id: NodeId,
}

impl Effect {
    /// Returns a number that `from_id` turns back into the effect, to pass it through another language.
    pub fn id(self) -> u64 {
        self.id.to_bits()
    }

    /// Returns the effect with a number that `id` gave. One that was disposed stays disposed.
    pub fn from_id(id: u64) -> Self {
        Self {
            id: NodeId::from_bits(id),
        }
    }

    /// Leaves a mark on the effect, for whoever finds it among the readers of a signal.
    pub fn set_mark(self, mark: u8) {
        runtime::set_mark(self.id, mark);
    }

    /// Returns the mark of the effect. It is 0 until `set_mark`.
    pub fn mark(self) -> u8 {
        runtime::mark(self.id)
    }

    pub fn dispose(self) {
        runtime::dispose(self.id);
    }
}

pub fn effect(mut f: impl FnMut() + 'static) -> Effect {
    let compute = Box::new(move |_| {
        f();
        false
    });
    let id = runtime::create(Kind::Effect, None, Some(compute));
    runtime::run_now(id);
    Effect { id }
}
