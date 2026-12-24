use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::rc::Rc;

use crate::effect::Effect;
use crate::runtime;
use crate::runtime::Value;
use crate::runtime::nodes::{Kind, NodeId};

const DISPOSED: &str = "signal used after its scope was disposed";
const OTHER_TYPE: &str = "signal holds a value of another type";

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
    /// Returns a number that `from_id` turns back into the signal, to pass it through another language.
    pub fn id(self) -> u64 {
        self.id.to_bits()
    }

    /// Returns the signal with a number that `id` gave. One that was disposed stays disposed.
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

    pub fn get_untracked(self) -> T
    where
        T: Clone,
    {
        self.with_untracked(T::clone)
    }

    pub fn with<R>(self, f: impl FnOnce(&T) -> R) -> R {
        with_value(self.id, true, f)
    }

    pub fn with_untracked<R>(self, f: impl FnOnce(&T) -> R) -> R {
        with_value(self.id, false, f)
    }

    /// Notifies observers only if the value changed.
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

    /// Changes the value in place and always notifies observers.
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

    /// Changes the value without notifying observers.
    pub fn set_untracked(self, value: T) {
        if let Some(mut held) = runtime::take(self.id) {
            match Rc::get_mut(&mut held).and_then(|held| held.downcast_mut()) {
                Some(place) => *place = value,
                None => held = Rc::new(value),
            }
            runtime::put(self.id, held);
        }
    }

    /// Returns the effects that read the signal, or `None` if a memo also reads it.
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

#[inline]
pub(super) fn with_value<T: 'static, R>(id: NodeId, tracked: bool, f: impl FnOnce(&T) -> R) -> R {
    let value: Value = runtime::read(id, tracked).expect(DISPOSED);
    f(value.downcast_ref().expect(OTHER_TYPE))
}

fn typed_taken<T: 'static>(id: NodeId) -> Rc<T> {
    let value = runtime::take(id).expect(DISPOSED).downcast();
    value.unwrap_or_else(|_| panic!("{OTHER_TYPE}"))
}
