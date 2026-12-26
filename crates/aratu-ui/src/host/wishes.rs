//! What the shell has to know after each call.

use std::time::Instant;

use aratu_shell::NativeView;

use super::keyboard::KeyboardRequest;
use super::{Host, read, with};
use crate::clock;

pub(crate) struct Wishes {
    pub(crate) caret: Option<[f32; 4]>,
    pub(crate) menu: Option<[f32; 4]>,
    pub(crate) fields_revision: u64,
    pub(crate) next_call: Option<Instant>,
    pub(crate) long_press: Option<f64>,
    pub(crate) sharpen_at: Option<Instant>,
    pub(crate) needs_frame: bool,
    pub(crate) has_requests: bool,
}

pub(crate) struct Requests {
    pub(crate) native_views: Vec<(u32, Option<NativeView>)>,
    pub(crate) keyboard: Option<KeyboardRequest>,
    pub(crate) shows_another_screen: bool,
}

impl Host {
    fn wishes(&self, now: Instant) -> Wishes {
        let calls = [
            self.next_blink(now),
            self.next_glide_event(now),
            self.next_indicator_fade(),
            self.compact_due(),
            self.next_autoscroll(),
            self.next_release(),
        ];
        let has_views = !self.native_views.changes.is_empty();
        Wishes {
            caret: self.caret_area(),
            menu: self.menu_area(),
            fields_revision: self.fields.revision,
            next_call: calls.into_iter().flatten().min(),
            long_press: self.next_long_press(),
            sharpen_at: self.motions.sharpen_at,
            needs_frame: self.look.is_behind || self.needs_inertia_frames(),
            has_requests: has_views
                || self.fields.keyboard_request.is_some()
                || self.accessibility.screen_changed,
        }
    }
}

pub(crate) fn wishes() -> Wishes {
    read(|host| host.wishes(clock::now()))
}

pub(crate) fn take_requests() -> Requests {
    with(|host| Requests {
        native_views: host.take_native_view_changes(),
        keyboard: host.fields.keyboard_request.take(),
        shows_another_screen: std::mem::take(&mut host.accessibility.screen_changed),
    })
}
