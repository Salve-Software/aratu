//! The accessibility service of the activity.

use std::time::Instant;

use aratu_android::Item;

use super::Runner;
use crate::{Access, AccessAction, App, Role};

fn access_items(read: &[Access], numbers: &[i32], scale: f32) -> Vec<Item> {
    let pixels = |points: f64| (points * f64::from(scale)).round() as i32;
    let item = |(access, number): (&Access, &i32)| {
        let [x, y, width, height] = access.frame.map(f64::from);
        let scroll = access.scroll.as_ref();
        let field = access.field.as_ref();
        let selection = field.and_then(|field| field.selection);
        let state = access.state;
        let marks = [
            scroll.is_some_and(|scroll| scroll.horizontal),
            selection.is_some(),
            field.is_some_and(|field| field.secure),
            field.is_some_and(|field| field.multiline),
            state.checked.is_some(),
            state.checked == Some(true),
            state.disabled,
            state.selected,
            state.adjustable,
        ];
        let marks = marks.map(i32::from);
        Item {
            number: *number,
            frame: [x, y, x + width, y + height].map(pixels),
            role: match access.role {
                Role::Text | Role::NativeView(_) => 0,
                Role::Header => 1,
                Role::Button => 2,
                Role::Image => 3,
                Role::TextField => 4,
                Role::Scroll => 5,
            },
            marks: (marks.iter().enumerate()).fold(0, |all, (at, mark)| all | mark << at),
            inside: access.scroller.map_or(-1, |at| at as i32),
            scrolled: scroll.map_or([0, 0], |to| [to.scrolled, to.extent].map(pixels)),
            selected: selection.map_or([0, 0], |ends| ends.map(|at| at as i32)),
            listed: [
                scroll
                    .and_then(|scroll| scroll.rows)
                    .map_or(-1, |rows| rows as i32),
                access.index.map_or(-1, |at| at as i32),
            ],
            words: [access.label.clone(), access.value.clone()],
        }
    };
    read.iter().zip(numbers).map(item).collect()
}

impl<A: App> Runner<A> {
    pub(super) fn has_screen_reader(&self) -> bool {
        self.is_reader_on && self.started
    }

    pub(super) fn send_access_changes(&mut self) {
        let scale = self.scale();
        let Some(bridge) = self.bridge.as_ref().filter(|_| self.has_screen_reader()) else {
            return;
        };
        if let Some(read) = self.session.access_changes(Instant::now()) {
            let numbers = self.access_ids.assign(read);
            let items = access_items(read, &numbers, scale);
            bridge.show_items(&items, self.session.take_screen_change());
        }
    }

    pub(super) fn perform_access_action(&mut self, number: i32, action: AccessAction) {
        let id = match self.access_ids.id(number) {
            Some(id) => id,
            None if matches!(action, AccessAction::SetFocusRing { .. }) => 0,
            None => return,
        };
        let Some(window) = &self.window else { return };
        let view = self.view(window);
        if self.session.perform_access_action(view, id, action) {
            self.request_frame();
        }
        self.apply_requests();
    }
}
