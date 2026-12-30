#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use aratu_render::{FrameStart, WindowRenderer};
use aratu_scene::{HitArea, Rgba, Scene};

#[cfg(target_vendor = "apple")]
use crate::editor_mirror::EditorMirror;
use crate::native::NativeViewChange;
use crate::stats::{FrameSample, Report};
use crate::trace::{self, in_span};
use crate::{
    Access, AccessAction, App, Appearance, Config, Cx, Input, Pointer, Preferences, Requests,
    TextInput, Tick, TracePoint, View, Waker,
};
#[cfg(any(target_os = "android", target_os = "ios"))]
use crate::{FormEvent, PassForm};

const ACCESS_INTERVAL: Duration = Duration::from_millis(100);

pub(crate) enum FrameOutcome {
    Drawn { more: bool },
    Retry,
    Skipped,
    Finished,
}

pub(crate) struct Session<A> {
    config: Config,
    app: A,
    scene: Scene,
    requests: Requests,
    waker: Waker,
    epoch: Option<Instant>,
    last_frame: Option<Instant>,
    last: Option<FrameSample>,
    frames: u64,
    samples: Vec<FrameSample>,
    last_access: Option<Vec<Access>>,
    last_access_at: Option<Instant>,
    seen_at: Option<Instant>,
}

impl<A: App> Session<A> {
    pub(crate) fn new(config: Config, app: A, waker: Waker) -> Self {
        Self {
            config,
            app,
            scene: Scene::new(),
            requests: Requests::default(),
            waker,
            epoch: None,
            last_frame: None,
            last: None,
            frames: 0,
            samples: Vec::new(),
            last_access: None,
            last_access_at: None,
            seen_at: None,
        }
    }

    pub(crate) fn set_seen_at(&mut self, seen: Option<Instant>) {
        self.seen_at = seen;
    }

    pub(crate) fn config(&self) -> &Config {
        &self.config
    }

    pub(crate) fn report(&self) -> Report {
        Report::new(&self.samples)
    }

    pub(crate) fn start(&mut self, view: View) {
        self.call(view, None, App::start);
    }

    fn call<R>(
        &mut self,
        view: View,
        input_time: Option<Instant>,
        call: impl FnOnce(&mut A, &mut Cx) -> R,
    ) -> R {
        let mut cx = Cx {
            scene: &mut self.scene,
            view,
            requests: &mut self.requests,
            waker: &self.waker,
            input_time,
            seen_at: self.seen_at,
        };
        call(&mut self.app, &mut cx)
    }

    #[cfg_attr(
        not(any(target_os = "android", target_vendor = "apple")),
        expect(dead_code, reason = "winit's shell has no app ended out of sight")
    )]
    pub(crate) fn save_state(&mut self) -> Vec<u8> {
        self.app.save_state()
    }

    #[cfg_attr(
        not(any(target_os = "android", target_vendor = "apple")),
        expect(dead_code, reason = "winit's shell has no app ended out of sight")
    )]
    pub(crate) fn restore_state(&mut self, saved: &[u8]) {
        self.app.restore_state(saved);
    }

    #[cfg_attr(
        not(any(target_os = "android", target_vendor = "apple")),
        expect(dead_code, reason = "winit does not say which link opened the app")
    )]
    pub(crate) fn open_link(&mut self, link: &str) {
        self.app.open_link(link);
    }

    pub(crate) fn set_preferences(&mut self, now: Preferences) {
        self.app.set_preferences(now);
    }

    #[cfg(feature = "hosted")]
    pub(crate) fn set_current(&mut self, is_current: bool) {
        self.app.set_current(is_current);
    }

    #[cfg(feature = "hosted")]
    pub(crate) fn takes_drag(&mut self, at: [f32; 2], travel: [f32; 2]) -> bool {
        self.app.takes_drag(&self.scene, at, travel)
    }

    pub(crate) fn end(&mut self) {
        self.app.end(&mut self.scene);
    }

    pub(crate) fn input(&mut self, view: View, input: Input, time: Instant) -> bool {
        let _part = trace::span(c"input");
        self.call(view, Some(time), |app, cx| app.input(cx, input));
        self.apply_config();
        self.requests.frame || self.scene.is_dirty()
    }

    pub(crate) fn trace(&mut self, view: View, pointer: Pointer, points: &[TracePoint]) -> bool {
        let _part = trace::span(c"input");
        let last = points.last().map(|point| point.time);
        self.call(view, last, |app, cx| app.traced(cx, pointer, points));
        self.apply_config();
        self.requests.frame || self.scene.is_dirty()
    }

    #[cfg_attr(
        not(any(target_os = "android", target_os = "ios", test)),
        expect(dead_code, reason = "a mouse gives all of its points as moves")
    )]
    pub(crate) fn take_followed(&mut self) -> Option<Pointer> {
        self.requests.followed.take()
    }

    fn apply_config(&mut self) {
        if let Some(new) = self.requests.config.take() {
            self.config.background = new.background;
            self.config.dark_background = new.dark_background;
            self.config.largest_text = new.largest_text;
        }
    }

    pub(crate) fn take_frame_at(&mut self) -> Option<Instant> {
        self.requests.frame_at.take()
    }

    pub(crate) fn take_text_input(&mut self) -> Option<Option<TextInput>> {
        self.requests.text_input.take()
    }

    #[cfg(target_vendor = "apple")]
    pub(crate) fn pass_input(&mut self, mirror: &mut EditorMirror) {
        let input = self.take_text_input();
        if let Some((pass, input)) = self.requests.pass_input.zip(input) {
            pass(mirror, input);
        }
    }

    // The function is only in an app that told of a form, as nothing else names it.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    pub(crate) fn take_form(&mut self) -> Option<(PassForm, Vec<FormEvent>)> {
        self.requests.form.take()
    }

    #[cfg_attr(
        not(any(target_os = "android", target_vendor = "apple")),
        expect(dead_code, reason = "in winit's shell going back never leaves the app")
    )]
    pub(crate) fn take_back(&mut self) -> Option<bool> {
        self.requests.back.take()
    }

    #[cfg_attr(
        not(any(target_os = "android", target_os = "ios")),
        expect(dead_code, reason = "a computer has no soft keyboard")
    )]
    pub(crate) fn take_shows_keyboard(&mut self) -> Option<bool> {
        self.requests.shows_keyboard.take()
    }

    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android", test)),
        expect(dead_code, reason = "winit's shell tells readers nothing yet")
    )]
    pub(crate) fn access_changes(&mut self, now: Instant) -> Option<&[Access]> {
        let last = self.last_access_at;
        let is_early = last.is_some_and(|last| now < last + ACCESS_INTERVAL);
        if !self.requests.access_changed || is_early {
            return None;
        }
        self.requests.access_changed = false;
        self.last_access_at = Some(now);
        let read = self.app.access();
        let new = self.last_access.as_ref() != Some(&read) || self.requests.screen;
        self.last_access = Some(read);
        self.last_access.as_deref().filter(|_| new)
    }

    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android", test)),
        expect(dead_code, reason = "winit's shell tells readers nothing yet")
    )]
    pub(crate) fn take_screen_change(&mut self) -> bool {
        std::mem::take(&mut self.requests.screen)
    }

    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android", test)),
        expect(dead_code, reason = "winit's shell tells readers nothing yet")
    )]
    pub(crate) fn next_access_change(&self) -> Option<Instant> {
        let changed = self.requests.access_changed;
        changed.then(|| {
            self.last_access_at
                .map_or_else(Instant::now, |at| at + ACCESS_INTERVAL)
        })
    }

    #[cfg_attr(
        not(any(target_os = "android", test)),
        expect(dead_code, reason = "only Android says when one comes")
    )]
    pub(crate) fn resend_access(&mut self) {
        self.requests.access_changed = true;
        (self.last_access, self.last_access_at) = (None, None);
    }

    pub(crate) fn access(&mut self) -> Vec<Access> {
        self.app.access()
    }

    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android")),
        expect(dead_code, reason = "winit's shell tells readers nothing yet")
    )]
    pub(crate) fn perform_access_action(
        &mut self,
        view: View,
        id: u64,
        action: AccessAction,
    ) -> bool {
        self.call(view, None, |app, cx| app.access_action(cx, id, action));
        self.requests.frame || self.scene.is_dirty()
    }

    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android")),
        expect(dead_code, reason = "winit's shell shows no views of the system's")
    )]
    pub(crate) fn native_view_at(&mut self, [x, y]: [f32; 2]) -> Option<(u32, [f32; 2])> {
        self.app.native_view_at(&self.scene, x, y)
    }

    #[cfg(target_os = "ios")]
    pub(crate) fn glass_at(&mut self, [x, y]: [f32; 2]) -> Option<(u32, [f32; 2])> {
        self.app.glass_at(&self.scene, x, y)
    }

    #[cfg_attr(
        not(target_os = "android"),
        expect(dead_code, reason = "UIKit and AppKit ask by the point")
    )]
    pub(crate) fn native_view_hit_areas(&mut self) -> Vec<(u32, HitArea)> {
        self.app.native_view_hit_areas(&self.scene)
    }

    #[cfg_attr(
        not(any(target_os = "ios", target_os = "android")),
        expect(dead_code, reason = "a wheel goes on to what is around by itself")
    )]
    pub(crate) fn can_drag_around(&mut self, view: u32, travel: [f32; 2]) -> bool {
        self.app.can_drag_around(view, travel)
    }

    #[cfg_attr(
        not(any(target_os = "ios", target_os = "android")),
        expect(dead_code, reason = "a desktop has no soft keyboard")
    )]
    pub(crate) fn keyboard_reach(&mut self, pointer: Pointer, to: [f32; 2]) -> Option<f32> {
        self.app.keyboard_reach(pointer, to)
    }

    #[cfg_attr(
        not(target_os = "android"),
        expect(dead_code, reason = "what is under a view shows through it elsewhere")
    )]
    pub(crate) fn color_under(&mut self, view: u32, appearance: Appearance) -> Rgba {
        let background = self.config.background_in(appearance);
        self.app.color_under(view).over(background)
    }

    pub(crate) fn frame(
        &mut self,
        renderer: &mut dyn WindowRenderer,
        view: View,
        views: &mut dyn FnMut(NativeViewChange),
    ) -> FrameOutcome {
        let _part = trace::span(c"frame");
        let before_acquire = Instant::now();
        match renderer.begin_frame() {
            FrameStart::Ready => {}
            FrameStart::Retry => return FrameOutcome::Retry,
            FrameStart::Skip => return FrameOutcome::Skipped,
        }

        let start = Instant::now();
        let tick = Tick {
            frame: self.frames,
            time: start - *self.epoch.get_or_insert(start),
            delta: self.last_frame.map_or(Duration::ZERO, |last| start - last),
            previous: self.last,
        };
        self.last_frame = Some(start);

        self.requests.frame = false;
        let frame = || self.call(view, None, |app, cx| app.frame(cx, tick));
        let animating = in_span(c"update", frame);
        self.requests.views.drain(..).for_each(views);
        self.apply_config();
        let updated = Instant::now();

        let sync = in_span(c"upload", || renderer.sync(&mut self.scene, view.scale));
        let uploaded = Instant::now();

        let background = self.config.background_in(view.appearance);
        let draw_calls = in_span(c"encode", || renderer.render(background));
        let encoded = Instant::now();

        in_span(c"present", || renderer.present());
        let presented = Instant::now();
        let sample = FrameSample {
            at: start,
            acquire: start - before_acquire,
            update: updated - start,
            upload: uploaded - updated,
            encode: encoded - uploaded,
            present: presented - encoded,
            bytes_uploaded: sync.bytes,
            buffer_writes: sync.writes,
            draw_calls,
        };
        self.last = Some(sample);

        if self.frames == 0
            && let Some(announce) = self.config.on_first_frame
        {
            announce();
        }

        if self.config.max_frames.is_some() {
            self.samples.push(sample);
        }

        self.frames += 1;
        if self.config.max_frames.is_some_and(|max| self.frames >= max) {
            return FrameOutcome::Finished;
        }
        let playing = self.scene.is_playing() && !renderer.plays_tracks();
        let wanted = self.requests.frame || renderer.wants_frame();
        FrameOutcome::Drawn {
            more: animating || playing || wanted || self.scene.is_dirty(),
        }
    }
}
