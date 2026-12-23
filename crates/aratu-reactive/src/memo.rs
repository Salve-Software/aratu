use std::marker::PhantomData;
use std::rc::Rc;

use crate::runtime;
use crate::runtime::nodes::{Kind, NodeId};
use crate::runtime::{Computed, Value};
use crate::signal::typed;

/// A derived value, recomputed only when one of its dependencies changes.
pub struct Memo<T> {
    id: NodeId,
    marker: PhantomData<fn() -> T>,
}

impl<T> Clone for Memo<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Memo<T> {}

impl<T: 'static> Memo<T> {
    /// Returns a number that `from_id` turns back into the memo, to pass it through another language.
    pub fn id(self) -> u64 {
        self.id.to_bits()
    }

    /// Returns the memo with a number that `id` gave. One that was disposed stays disposed.
    pub fn from_id(id: u64) -> Self {
        Self {
            id: NodeId::from_bits(id),
            marker: PhantomData,
        }
    }

    pub fn get(self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    pub fn with<R>(self, f: impl FnOnce(&T) -> R) -> R {
        f(&typed::<T>(self.id, true))
    }

    pub fn with_untracked<R>(self, f: impl FnOnce(&T) -> R) -> R {
        f(&typed::<T>(self.id, false))
    }
}

pub fn memo<T: PartialEq + 'static>(mut f: impl FnMut() -> T + 'static) -> Memo<T> {
    let compute = Box::new(move |old: Option<Value>| {
        let new = f();
        let same = old
            .as_deref()
            .and_then(|old| old.downcast_ref::<T>())
            .is_some_and(|old| *old == new);
        Computed {
            value: Some(Rc::new(new)),
            changed: !same,
        }
    });
    Memo {
        id: runtime::create(Kind::Memo, None, Some(compute)),
        marker: PhantomData,
    }
}
