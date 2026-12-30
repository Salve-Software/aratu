//! The accessibility service of the activity.

use std::time::Instant;

use aratu_android::{AccessItem, AccessRole};

use super::Runner;
use crate::access_ids::AccessIds;
use crate::tab_bars::{Told, sides_around, with_tab_bars};
use crate::{Access, AccessAction, AccessScroll, App, Role};

const ID_OF_FIRST_BAR: i32 = -2;

fn in_pixels(points: f64, scale: f32) -> i32 {
    (points * f64::from(scale)).round() as i32
}

fn to_bar(tabs: &[Access], id: i32, parent: Option<usize>, scale: f32) -> AccessItem {
    AccessItem {
        id,
        role: AccessRole::TabBar,
        flags: 0,
        parent: parent.map(|at| at as i32),
        frame: sides_around(tabs).map(|side| in_pixels(side.into(), scale)),
        scroll: [0; 2],
        selection: [0; 2],
        table: Some([1, tabs.len() as i32]),
        cell: None,
        label: String::new(),
        value: String::new(),
        role_name: "",
        actions: Vec::new(),
    }
}

fn table_of(list: &AccessScroll) -> Option<[i32; 2]> {
    Some([list.rows? as i32, list.columns as i32])
}

fn cell_of(access: &Access) -> Option<[i32; 2]> {
    Some([access.index? as i32, access.column.unwrap_or(0) as i32])
}

fn to_item(access: &Access, id: i32, parent: Option<usize>, scale: f32) -> AccessItem {
    let pixels = |points: f64| in_pixels(points, scale);
    let [x, y, width, height] = access.frame.map(f64::from);
    let scroll = access.scroll.as_ref();
    let selection = access.field.as_ref().and_then(|field| field.selection);
    AccessItem {
        id,
        role: match access.role {
            Role::Text | Role::NativeView(_) => AccessRole::Text,
            Role::Header => AccessRole::Header,
            Role::Button => AccessRole::Button,
            Role::Link => AccessRole::Link,
            Role::Tab => AccessRole::Tab,
            Role::Image => AccessRole::Image,
            Role::TextField => AccessRole::TextField,
            Role::Scroll => AccessRole::Scroll,
        },
        flags: flags_of(access),
        parent: parent.map(|at| at as i32),
        frame: [x, y, x + width, y + height].map(pixels),
        scroll: scroll.map_or([0, 0], |scroll| {
            [scroll.scrolled, scroll.extent].map(pixels)
        }),
        selection: selection.map_or([0, 0], |ends| ends.map(|offset| offset as i32)),
        table: scroll.and_then(table_of),
        cell: None,
        label: if access.hint.is_empty() {
            access.label.clone()
        } else {
            format!("{}, {}", access.label, access.hint)
        },
        value: access.value.clone(),
        role_name: access.role_name,
        actions: access.actions.clone(),
    }
}

fn to_items(elements: &[Access], ids: &[i32], scale: f32) -> Vec<AccessItem> {
    let mut ids = ids.iter().copied().peekable();
    let told = with_tab_bars(elements).into_iter().enumerate();
    let items = told.filter_map(|(at, (told, parent))| match told {
        Told::TabBar(tabs) => {
            let id = ID_OF_FIRST_BAR - ids.peek()?;
            Some(to_bar(tabs, id, parent, scale))
        }
        Told::Element(access) => {
            let mut item = to_item(access, ids.next()?, parent, scale);
            item.cell = if access.role == Role::Tab {
                parent.map(|bar| [0, (at - bar - 1) as i32])
            } else {
                cell_of(access)
            };
            Some(item)
        }
    });
    items.collect()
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
            AccessItem::MIRRORED,
            scroll.is_some_and(|scroll| scroll.is_mirrored),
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

#[derive(Default)]
pub(super) struct ScreenReader {
    is_on: bool,
    ids: AccessIds,
}

impl ScreenReader {
    pub(super) fn turned(is_on: bool) -> Self {
        Self {
            is_on,
            ids: AccessIds::default(),
        }
    }
}

impl<A: App> Runner<A> {
    pub(super) fn has_screen_reader(&self) -> bool {
        self.reader.is_on && self.life.has_started
    }

    pub(super) fn send_access_changes(&mut self) {
        let scale = self.scale();
        if !self.has_screen_reader() {
            return;
        }
        if let Some(elements) = self.session.access_changes(Instant::now()) {
            let ids = self.reader.ids.assign(elements);
            let items = to_items(elements, &ids, scale);
            let is_new_screen = self.session.take_screen_change();
            self.bridge.update_accessibility(&items, is_new_screen);
        }
    }

    pub(super) fn perform_access_action(&mut self, id: i32, action: AccessAction) {
        let id = match self.reader.ids.id(id) {
            Some(id) => id,
            None if matches!(action, AccessAction::SetFocusRing { .. }) => 0,
            None => return,
        };
        let Some(size) = self.place.size() else {
            return;
        };
        let view = self.view(size);
        if self.session.perform_access_action(view, id, action) {
            self.request_frame();
        }
        self.apply_requests();
    }
}
