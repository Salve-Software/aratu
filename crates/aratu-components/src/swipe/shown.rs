//! The actions of a row while it is moved: each side is a pile that opens like a fan.

use std::rc::Rc;
use std::time::Duration;

use aratu_ui::{
    Element, Justify, PanAxis, Signal, Spring, after, column, effect, icon, one_of, row, signal,
    spring, text,
};

use super::SwipeAction;
use super::gesture::{ACTION_WIDTH, Swipe};
use crate::button::{PRESSED_SHADE, show_press};
use crate::text::capped_size;
use crate::theme;

const TAKEOVER: Spring = Spring::new(5.0, 1.0);
const TIME_TO_LEAVE: Duration = Duration::from_millis(600);
const MOST_GROWTH: f32 = 1.4;

impl Swipe {
    pub(super) fn actions(self: Rc<Self>) -> Element {
        let takeover = signal(0.0);
        let is_far = self.is_far;
        effect(move || {
            let to = if is_far.get() { 1.0 } else { 0.0 };
            spring(takeover, to, TAKEOVER);
        });
        let leaving = Rc::clone(&self);
        effect(move || {
            if leaving.is_leaving.get() {
                let row = Rc::clone(&leaving);
                after(TIME_TO_LEAVE, move || row.close());
            }
        });
        let [left, outside, dragged] = [(); 3].map(|()| Rc::clone(&self));
        let mut actions = Vec::new();
        for (side, way) in self.sides.iter().zip([1.0, -1.0]) {
            for (at, action) in side.iter().enumerate().rev() {
                let place = Place {
                    way,
                    at,
                    count: side.len(),
                    offset: self.offset,
                    takeover,
                };
                actions.push(self.action(action, place));
            }
        }
        row()
            .fill()
            .on_press(move |is_down| {
                if !is_down {
                    left.close();
                }
            })
            .on_press_outside(move || outside.close())
            .on_pan(PanAxis::Horizontal, move |pan| dragged.drag(pan))
            .children(actions)
    }

    fn action(self: &Rc<Self>, action: &SwipeAction, place: Place) -> Element {
        let press = signal(0.0);
        let color = Rc::clone(&action.color);
        let ink = {
            let color = Rc::clone(&action.color);
            move || theme::ink_on(color())
        };
        let (name, letters) = (Rc::clone(&action.name), ink.clone());
        let name = move |size| {
            let name = Rc::clone(&name);
            text(move || name())
                .font_size(size)
                .max_lines(1)
                .color(letters.clone())
        };
        let (run, row_of) = (Rc::clone(&action.run), Rc::clone(self));
        let label = column()
            .width(ACTION_WIDTH)
            .center()
            .gap(2.0)
            .offset(move || [place.label_offset(), 0.0])
            .children(
                action
                    .icon
                    .map(|image| icon(image).font_size(22.0).color(ink.clone())),
            )
            .child(one_of(|| capped_size(13.0, MOST_GROWTH), name));
        let justify = if place.way > 0.0 {
            Justify::End
        } else {
            Justify::Start
        };
        row()
            .absolute()
            .inset(0.0)
            .justify(justify)
            .background(move || color().mix(ink(), press.get() * PRESSED_SHADE))
            .slide([-place.way, 0.0])
            .offset(move || [place.edge(), 0.0])
            .on_press(move |is_down| {
                show_press(press, is_down);
                if !is_down {
                    row_of.close();
                }
            })
            .on_tap(move || run())
            .child(label)
    }
}

// Where an action of a side is: `at` counts from the edge of the row, `way` is 1 on the left side.
#[derive(Clone, Copy)]
struct Place {
    way: f32,
    at: usize,
    count: usize,
    offset: Signal<f32>,
    takeover: Signal<f32>,
}

impl Place {
    fn takeover(self) -> f32 {
        if self.at == 0 {
            self.takeover.get()
        } else {
            0.0
        }
    }

    fn edge(self) -> f32 {
        let part = (self.at + 1) as f32 / self.count as f32;
        self.offset.get() * (part + (1.0 - part) * self.takeover())
    }

    fn label_offset(self) -> f32 {
        let width = self.offset.get().abs() / self.count as f32;
        let spare = (width - ACTION_WIDTH).max(0.0) / 2.0;
        -self.way * spare * (1.0 - self.takeover())
    }
}
