//! Every control as somebody uses it: twice at once, with large letters, on a small phone, with more in
//! it than there is room for.

mod avatars;
mod badges;
mod bars;
mod buttons;
mod cards;
mod dates;
mod days;
mod dialogs;
mod disabled;
mod empty_states;
mod forms;
mod ink;
mod less_motion;
mod letters;
mod menus;
mod more_contrast;
mod names;
mod numbers;
mod pages;
mod phone;
mod rows;
mod searches;
mod segments;
mod sheets;
mod sliders;
mod steppers;
mod swipes;
mod toasts;
mod wheels;

use aratu_ui::{Signal, signal};

// What was done, in its order.
#[derive(Clone, Copy)]
struct Done(Signal<Vec<&'static str>>);

impl Done {
    fn new() -> Self {
        Self(signal(Vec::new()))
    }

    fn tell(self, what: &'static str) -> impl Fn() + Copy + 'static {
        move || self.0.update(|done| done.push(what))
    }

    fn get(self) -> Vec<&'static str> {
        self.0.get_untracked()
    }
}
