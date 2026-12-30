//! Draws a widget, for a system that shows it as a picture.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_ui::images::{Apart, color_of_window, draw_apart};
use aratu_ui::{Access, Config, Headless, Image, Insets, Moment, Rgba, Role};
use serde::Serialize;

use crate::data::Taken;
use crate::{Describe, Place, Size, Widgets, links};

// The system gets it beside the picture, as JSON.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct Told {
    label: String,
    background: [u8; 4],
    opens: Option<String>,
    changes_at: Option<i64>,
    links: Vec<Link>,
}

#[derive(Debug, PartialEq, Serialize)]
struct Link {
    opens: String,
    label: String,
    frame: [f32; 4],
}

impl Told {
    fn new(place: &Place, background: Rgba, mut read: Vec<Access>) -> Self {
        read.retain(|part| part.role != Role::Scroll);
        let links = links::take().into_iter().map(|(opens, frame)| Link {
            opens,
            label: said(read.extract_if(.., |part| is_within(part.frame, frame))),
            frame,
        });
        let links = links.collect();
        Self {
            label: said(read.into_iter()),
            background: background.0,
            opens: place.opens.clone(),
            changes_at: place.changes_at.map(Moment::unix_millis),
            links,
        }
    }
}

fn said(parts: impl Iterator<Item = Access>) -> String {
    let labels: Vec<_> = parts.map(|part| part.label).collect();
    labels.join(", ")
}

fn is_within([x, y, width, height]: [f32; 4], frame: [f32; 4]) -> bool {
    let middle = [x + width / 2.0, y + height / 2.0];
    (0..2).all(|side| (frame[side]..=frame[side] + frame[side + 2]).contains(&middle[side]))
}

// Returns `None` for a widget that this version of the app does not have.
#[cfg_attr(
    not(any(target_os = "ios", target_os = "android", test)),
    expect(dead_code, reason = "computers have no widgets")
)]
pub(crate) fn draw(
    widgets: &Widgets,
    name: &str,
    size: Size,
    apart: &Apart,
) -> Option<(Image, Told)> {
    let (_, describe) = widgets.all.iter().find(|(known, _)| *known == name)?;
    let place = RefCell::new(Place::new(size, apart.size));
    links::forget();
    let element = || describe(&mut place.borrow_mut());
    let drawn = draw_apart(apart, widgets.look, element, |read| {
        let place = place.borrow();
        let background = place.background.unwrap_or_else(color_of_window);
        let is_put_behind_by_the_system = cfg!(target_os = "ios");
        let behind = if is_put_behind_by_the_system {
            Rgba::TRANSPARENT
        } else {
            background
        };
        (Told::new(&place, background, read), behind)
    });
    Some(drawn)
}

/// Shows a widget in a test in place of the app, as large as on an iPhone 16 and with what the app gave it:
/// `shown(look, tide, Size::Medium).read()`.
pub fn shown(look: fn() -> Config, widget: Describe, size: Size) -> Headless {
    let room = match size {
        Size::Small => [158.0, 158.0],
        Size::Medium => [338.0, 158.0],
        Size::Large => [338.0, 354.0],
    };
    let (given, background) = (Taken::from_test(), Rc::new(Cell::new(None)));
    let behind = Rc::clone(&background);
    let mut app = Headless::launch(move || {
        aratu_ui::run(look(), move || {
            given.give();
            let mut place = Place::new(size, room);
            let element = widget(&mut place);
            behind.set(place.background);
            element
        })
    });
    app.set_safe_area(Insets::default());
    app.set_size(room[0], room[1]);
    if let Some(color) = background.get() {
        app.set_background(color);
    }
    app
}
