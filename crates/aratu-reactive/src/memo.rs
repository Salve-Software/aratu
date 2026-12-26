use std::marker::PhantomData;
use std::rc::Rc;

use crate::runtime;
use crate::runtime::nodes::{Kind, NodeId};
use crate::signal::with_value;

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

    #[cfg_attr(debug_assertions, track_caller)]
    pub fn get(self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    #[cfg_attr(debug_assertions, track_caller)]
    pub fn get_untracked(self) -> T
    where
        T: Clone,
    {
        self.with_untracked(T::clone)
    }

    #[cfg_attr(debug_assertions, track_caller)]
    pub fn with<R>(self, f: impl FnOnce(&T) -> R) -> R {
        with_value(self.id, true, f)
    }

    #[cfg_attr(debug_assertions, track_caller)]
    pub fn with_untracked<R>(self, f: impl FnOnce(&T) -> R) -> R {
        with_value(self.id, false, f)
    }
}

pub fn memo<T: PartialEq + 'static>(mut f: impl FnMut() -> T + 'static) -> Memo<T> {
    let compute = Box::new(move |id: NodeId| {
        let new = f();
        let mut held = runtime::take(id);
        let last = held.as_deref().and_then(|last| last.downcast_ref::<T>());
        let has_changed = last.is_none_or(|last| *last != new);
        let place = held.as_mut().and_then(Rc::get_mut);
        match place.and_then(|place| place.downcast_mut::<T>()) {
            Some(place) => *place = new,
            None => held = Some(Rc::new(new)),
        }
        if let Some(held) = held {
            runtime::put(id, held);
        }
        has_changed
    });
    Memo {
        id: runtime::create(Kind::Memo, None, Some(compute)),
        marker: PhantomData,
    }
}
