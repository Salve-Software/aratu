//! Whether each image is there, as its element tells a signal.

use aratu_reactive::{Effect, Signal, effect};

use super::Pictures;
use crate::element::media::ImageState;
use crate::host::bindings::Binding;
use crate::host::{Host, with};
#[cfg(test)]
use crate::host::{nodes::NodeRef, read};

pub(super) struct ToldState {
    signal: Signal<ImageState>,
    state: ImageState,
    is_asked_again: bool,
    pub(super) has_another_source: bool,
}

impl ToldState {
    pub(super) fn new(
        node: usize,
        signal: Option<Signal<ImageState>>,
        bindings: &mut Vec<Binding>,
    ) -> Option<Self> {
        let signal = signal?;
        bindings.push(Binding::ImageState(node, signal));
        Some(Self {
            signal,
            state: signal.get_untracked(),
            is_asked_again: false,
            has_another_source: false,
        })
    }

    pub(super) fn take_question(&mut self) -> bool {
        std::mem::take(&mut self.is_asked_again)
    }
}

impl Pictures {
    pub(super) fn note_state(&mut self, index: usize, is_there: bool) {
        let Some(shown) = &mut self.shown[index] else {
            return;
        };
        let Some(told) = &mut shown.told else {
            return;
        };
        let is_another = std::mem::take(&mut told.has_another_source);
        let state = match &shown.key {
            _ if is_there => ImageState::Shown,
            Some(key) => self.decoded.state_of(key),
            None if is_another => ImageState::Loading,
            None => return,
        };
        if std::mem::replace(&mut told.state, state) != state {
            self.states.push((told.signal, state));
        }
    }

    pub(crate) fn has_news(&self) -> bool {
        self.densities.len() + self.states.len() != 0
    }
}

impl Host {
    fn ask_again_for_image(&mut self, node: usize) {
        let index = self.pictures.of_node.get(node);
        let shown = index.and_then(|at| self.pictures.shown[at].as_mut());
        let told = shown.and_then(|shown| shown.told.as_mut());
        if let Some(told) = told.filter(|told| told.state == ImageState::Failed) {
            told.is_asked_again = true;
            self.pictures.changed.push(node);
        }
    }
}

pub(crate) fn bind_image_state(node: usize, state: Signal<ImageState>) -> Effect {
    effect(move || {
        if state.get() == ImageState::Loading {
            with(|host| host.ask_again_for_image(node));
        }
    })
}

#[cfg(test)]
pub(crate) fn is_image_there(node: NodeRef) -> Option<bool> {
    read(|host| {
        let index = host.pictures.of_node.get(node.node)?;
        let shown = host.pictures.shown[index].as_ref()?;
        shown.key.as_ref().map(|_| shown.mark.is_some())
    })
}

pub(crate) fn tell_states() {
    let states = with(|host| std::mem::take(&mut host.pictures.states));
    for (signal, state) in states {
        if signal.is_alive() && signal.get_untracked() != state {
            signal.set(state);
        }
    }
}
