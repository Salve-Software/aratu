//! Values that tell what read them once they change.

use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::rc::Rc;

use crate::effect::Effect;
use crate::runtime;
use crate::runtime::Value;
use crate::runtime::nodes::{Kind, NodeId};

/// An observable value; copying the handle does not copy the value.
pub struct Signal<T> {
    id: NodeId,
    marker: PhantomData<fn() -> T>,
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Signal<T> {}

/// Two handles are equal when they are the same signal, whatever it holds.
impl<T> PartialEq for Signal<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T> Eq for Signal<T> {}

impl<T> Hash for Signal<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl<T: 'static> Signal<T> {
    pub fn get(self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    pub fn get_untracked(self) -> T
    where
        T: Clone,
    {
        self.with_untracked(T::clone)
    }

    pub fn with<R>(self, f: impl FnOnce(&T) -> R) -> R {
        f(&typed::<T>(self.id, true))
    }

    pub fn with_untracked<R>(self, f: impl FnOnce(&T) -> R) -> R {
        f(&typed::<T>(self.id, false))
    }

    /// Notifies dependents only if the value differs from the current one.
    pub fn set(self, value: T)
    where
        T: PartialEq,
    {
        let mut current = typed_taken::<T>(self.id);
        if *current == value {
            return runtime::put(self.id, current);
        }
        match Rc::get_mut(&mut current) {
            Some(slot) => {
                *slot = value;
                runtime::write(self.id, current);
            }
            None => runtime::write(self.id, Rc::new(value)),
        }
    }

    /// Changes the value in place and always notifies dependents.
    pub fn update(self, f: impl FnOnce(&mut T)) {
        let mut value = typed_taken::<T>(self.id);
        let slot = Rc::get_mut(&mut value)
            .unwrap_or_else(|| panic!("signal updated while it is being read"));
        f(slot);
        runtime::write(self.id, value);
    }

    pub fn is_alive(self) -> bool {
        runtime::is_alive(self.id)
    }

    /// Changes the value without telling what reads it.
    pub fn set_unseen(self, value: T) {
        if let Some(mut held) = runtime::take(self.id) {
            match Rc::get_mut(&mut held).and_then(|held| held.downcast_mut()) {
                Some(place) => *place = value,
                None => held = Rc::new(value),
            }
            runtime::put(self.id, held);
        }
    }

    /// The effects that read the signal, or `None` when something else does, as a memo.
    pub fn readers(self) -> Option<Vec<Effect>> {
        let readers = runtime::effects_reading(self.id)?;
        Some(readers.into_iter().map(|id| Effect { id }).collect())
    }
}

pub fn signal<T: 'static>(value: T) -> Signal<T> {
    Signal {
        id: runtime::create(Kind::Signal, Some(Rc::new(value)), None),
        marker: PhantomData,
    }
}

pub(super) fn typed<T: 'static>(id: NodeId, tracked: bool) -> Rc<T> {
    downcast(runtime::read(id, tracked))
}

fn typed_taken<T: 'static>(id: NodeId) -> Rc<T> {
    downcast(runtime::take(id))
}

fn downcast<T: 'static>(value: Option<Value>) -> Rc<T> {
    value
        .expect("signal used after its scope was disposed")
        .downcast::<T>()
        .unwrap_or_else(|_| panic!("signal holds a value of another type"))
}
