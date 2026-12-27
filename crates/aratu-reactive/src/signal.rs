use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::rc::Rc;

use crate::effect::Effect;
use crate::runtime;
use crate::runtime::nodes::{Kind, NodeId};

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

    /// Notifies observers only if the value changed. Like the other changes, it does nothing after
    /// what made the signal is gone, such as a screen that was closed.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn set(self, value: T)
    where
        T: PartialEq,
    {
        let Some(mut current) = typed_taken::<T>(self.id) else {
            return;
        };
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
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn update(self, f: impl FnOnce(&mut T)) {
        self.maybe_update(|value| {
            f(value);
            true
        });
    }

    /// Changes the value in place, and notifies observers if `f` returns true.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn maybe_update(self, f: impl FnOnce(&mut T) -> bool) {
        let Some(mut value) = typed_taken::<T>(self.id) else {
            return;
        };
        let Some(slot) = Rc::get_mut(&mut value) else {
            panic!("a signal was changed inside of its own `with`");
        };
        if f(slot) {
            runtime::write(self.id, value);
        } else {
            runtime::put(self.id, value);
        }
    }

    /// Returns whether what made the signal is still there. If not, it cannot be read.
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

    /// Returns the effects that read the signal themselves, and whether a memo also does.
    pub fn direct_readers(self) -> (Vec<Effect>, bool) {
        let (readers, has_memos) = runtime::effects_and_memos_reading(self.id);
        let readers = readers.into_iter().map(|id| Effect { id });
        (readers.collect(), has_memos)
    }
}

pub fn signal<T: 'static>(value: T) -> Signal<T> {
    Signal {
        id: runtime::create(Kind::Signal, Some(Rc::new(value)), None),
        marker: PhantomData,
    }
}

/// A signal in no scope, for a thread local. Each app of the thread has its own value of it, which is
/// `initial` at first.
#[inline]
pub fn signal_per_app<T: 'static>(initial: impl Fn() -> T + 'static) -> Signal<T> {
    let signal = runtime::unowned(|| signal(initial()));
    #[cfg(feature = "hosted")]
    runtime::apps::give_each_app_a_value(signal.id, move || Rc::new(initial()));
    signal
}

#[inline]
#[cfg_attr(debug_assertions, track_caller)]
pub(super) fn with_value<T: 'static, R>(id: NodeId, tracked: bool, f: impl FnOnce(&T) -> R) -> R {
    if tracked {
        runtime::once::note_read(id);
    }
    let Some(value) = runtime::read(id, tracked) else {
        refuse_to_read(id);
    };
    f(value.downcast_ref().expect(OTHER_TYPE))
}

#[cold]
#[cfg_attr(debug_assertions, track_caller)]
fn refuse_to_read(id: NodeId) -> ! {
    assert!(
        !runtime::is_alive(id),
        "a signal was read inside of its own `update`, which is given the value"
    );
    panic!(
        "a signal or a memo was read after what made it was gone, such as a screen that was \
         closed; a task reads what it needs before it waits"
    );
}

#[cfg_attr(debug_assertions, track_caller)]
fn typed_taken<T: 'static>(id: NodeId) -> Option<Rc<T>> {
    let Some(value) = runtime::take(id) else {
        assert!(
            !runtime::is_alive(id),
            "a signal was changed inside of its own `update`"
        );
        return None;
    };
    let value = value.downcast();
    Some(value.unwrap_or_else(|_| panic!("{OTHER_TYPE}")))
}
