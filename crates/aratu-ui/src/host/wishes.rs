//! What the shell has to know after each call.

use std::time::Instant;

use aratu_shell::NativeView;

use super::fields::hooks::FormHooks;
use super::keyboard::KeyboardRequest;
use super::{Host, keeping_rest};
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
    pub(crate) form: Option<&'static FormHooks>,
    pub(crate) shows_another_screen: bool,
    pub(crate) says_something_else: bool,
}

impl Host {
    fn wishes(&self, now: Instant) -> Wishes {
        let calls = [
            self.rest.until,
            self.next_glide_event(now),
            self.next_autoscroll(),
        ];
        let has_views = !self.native_views.changes.is_empty();
        Wishes {
            caret: self.caret_area(),
            menu: self.menu_area(),
            fields_revision: self.fields.revision,
            next_call: calls.into_iter().flatten().min(),
            long_press: self.next_long_press(),
            sharpen_at: self.motions.sharpen_at,
            needs_frame: !self.rest.holds || self.rest.has_work || self.needs_inertia_frames(),
            has_requests: has_views
                || self.fields.keyboard_request.is_some()
                || self.fields.form.has_news()
                || self.accessibility.screen_changed
                || self.accessibility.changed,
        }
    }
}

// From here on, what uses the host wakes the app.
pub(crate) fn end_call() -> Wishes {
    keeping_rest(|host| {
        host.rest.is_between_calls = true;
        host.wishes(clock::now())
    })
}

#[cfg(test)]
pub(crate) fn wishes() -> Wishes {
    super::read(|host| host.wishes(clock::now()))
}

pub(crate) fn take_requests() -> Requests {
    keeping_rest(|host| Requests {
        native_views: host.take_native_view_changes(),
        keyboard: host.take_keyboard_request(),
        form: host.fields.hooks.filter(|_| host.fields.form.has_news()),
        shows_another_screen: std::mem::take(&mut host.accessibility.screen_changed),
        says_something_else: std::mem::take(&mut host.accessibility.changed),
    })
}
