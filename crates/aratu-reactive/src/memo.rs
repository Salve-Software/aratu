//! Values made of others, once those change and it is asked for.

use std::marker::PhantomData;
use std::rc::Rc;

use crate::runtime;
use crate::runtime::nodes::{Kind, NodeId};
use crate::runtime::{Computed, Value};
use crate::signal::typed;

/// A derived value, recomputed only when what it read has changed.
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
