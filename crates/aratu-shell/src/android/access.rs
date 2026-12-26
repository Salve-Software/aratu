//! The accessibility service of the activity.

use std::time::Instant;

use aratu_android::{AccessItem, AccessRole};

use super::Runner;
use crate::{Access, AccessAction, App, Role};

fn to_item(access: &Access, id: i32, scale: f32) -> AccessItem {
    let pixels = |points: f64| (points * f64::from(scale)).round() as i32;
    let [x, y, width, height] = access.frame.map(f64::from);
    let scroll = access.scroll.as_ref();
    let selection = access.field.as_ref().and_then(|field| field.selection);
    AccessItem {
        id,
        role: match access.role {
            Role::Text | Role::NativeView(_) => AccessRole::Text,
            Role::Header => AccessRole::Header,
            Role::Button => AccessRole::Button,
            Role::Image => AccessRole::Image,
            Role::TextField => AccessRole::TextField,
            Role::Scroll => AccessRole::Scroll,
        },
        flags: flags_of(access),
        parent: access.scroller.map(|index| index as i32),
        frame: [x, y, x + width, y + height].map(pixels),
        scroll: scroll.map_or([0, 0], |scroll| {
            [scroll.scrolled, scroll.extent].map(pixels)
        }),
        selection: selection.map_or([0, 0], |ends| ends.map(|offset| offset as i32)),
        row_count: scroll
            .and_then(|scroll| scroll.rows)
            .map(|rows| rows as i32),
        row_index: access.index.map(|index| index as i32),
        label: if access.hint.is_empty() {
            access.label.clone()
        } else {
            format!("{}, {}", access.label, access.hint)
        },
        value: access.value.clone(),
        actions: access.actions.clone(),
    }
}

fn flags_of(access: &Access) -> i32 {
    let state = access.state;
    let scroll = access.scroll.as_ref();
    let field = access.field.as_ref();
    let flags = [
        (
            AccessItem::HORIZONTAL,
            scroll.is_some_and(|scroll| scroll.horizontal),
        ),
        (
            AccessItem::FOCUSED,
            field.is_some_and(|field| field.selection.is_some()),
        ),
        (
            AccessItem::PASSWORD,
            field.is_some_and(|field| field.secure),
        ),
        (
            AccessItem::MULTILINE,
            field.is_some_and(|field| field.multiline),
        ),
        (AccessItem::CHECKABLE, state.checked.is_some()),
        (AccessItem::CHECKED, state.checked == Some(true)),
        (AccessItem::DISABLED, state.disabled),
        (AccessItem::SELECTED, state.selected),
        (AccessItem::ADJUSTABLE, state.adjustable),
    ];
    let set = flags.iter().filter(|(_, is_set)| *is_set);
    set.map(|(flag, _)| flag).sum()
}

impl<A: App> Runner<A> {
    pub(super) fn has_screen_reader(&self) -> bool {
        self.is_reader_on && self.started
    }

    pub(super) fn send_access_changes(&mut self) {
        let scale = self.scale();
        if !self.has_screen_reader() {
            return;
        }
        if let Some(elements) = self.session.access_changes(Instant::now()) {
            let ids = self.access_ids.assign(elements);
            let items: Vec<AccessItem> = elements
                .iter()
                .zip(ids)
                .map(|(access, id)| to_item(access, id, scale))
                .collect();
            let is_new_screen = self.session.take_screen_change();
            self.bridge.update_accessibility(&items, is_new_screen);
        }
    }

    pub(super) fn perform_access_action(&mut self, id: i32, action: AccessAction) {
        let id = match self.access_ids.id(id) {
            Some(id) => id,
            None if matches!(action, AccessAction::SetFocusRing { .. }) => 0,
            None => return,
        };
        let Some(window) = &self.window else { return };
        let view = self.view(window.size());
        if self.session.perform_access_action(view, id, action) {
            self.request_frame();
        }
        self.apply_requests();
    }
}
