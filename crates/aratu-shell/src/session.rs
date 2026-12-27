use std::time::{Duration, Instant};

use aratu_render::{FrameStart, WindowRenderer};
use aratu_scene::{HitArea, Rgba, Scene};

use crate::native::NativeViewChange;
use crate::stats::{FrameSample, Report};
use crate::trace::{self, in_span};
use crate::{
    Access, AccessAction, App, Appearance, Config, Cx, Input, Pointer, Preferences, Requests,
    TextInput, Tick, TracePoint, View, Waker,
};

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

    #[cfg_attr(
        not(target_vendor = "apple"),
        expect(dead_code, reason = "only UIKit and AppKit ask when they want")
    )]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AccessScroll, AccessState, Appearance, Capitalize, EditState, Keyboard, ReturnKey, Role,
        scroller_around,
    };
    use aratu_render::SyncStats;
    use aratu_scene::Rgba;

    #[derive(Default)]
    struct Recorder(Vec<Tick>);

    impl App for Recorder {
        fn start(&mut self, _: &mut Cx) {}

        fn frame(&mut self, _: &mut Cx, tick: Tick) -> bool {
            self.0.push(tick);
            true
        }
    }

    struct Renderer(FrameStart);

    impl WindowRenderer for Renderer {
        fn resize(&mut self, _: u32, _: u32) {}

        fn size(&self) -> (u32, u32) {
            (8, 8)
        }

        fn begin_frame(&mut self) -> FrameStart {
            std::mem::replace(&mut self.0, FrameStart::Ready)
        }

        fn sync(&mut self, _: &mut Scene, _: f32) -> SyncStats {
            SyncStats {
                bytes: 32,
                writes: 1,
            }
        }

        fn render(&mut self, _: Rgba) -> u32 {
            3
        }

        fn present(&mut self) {}
    }

    const VIEW: View = View {
        width: 8.0,
        height: 8.0,
        scale: 1.0,
        safe_area: crate::Insets::all(0.0),
        bottom_bar: 0.0,
        appearance: crate::Appearance::Light,
        text_scale: 1.0,
        drawn_ahead: [0.0, 0.0],
    };

    #[test]
    fn an_app_without_dark_colors_is_shown_light() {
        let light = Config::default();
        assert_eq!(light.appearance_in(Appearance::Dark), Appearance::Light);
        assert_eq!(light.background_in(Appearance::Dark), Rgba::WHITE);
        let both = Config {
            dark_background: Some(Rgba::BLACK),
            ..Config::default()
        };
        assert_eq!(both.appearance_in(Appearance::Dark), Appearance::Dark);
        assert_eq!(both.background_in(Appearance::Dark), Rgba::BLACK);
        assert_eq!(both.background_in(Appearance::Light), Rgba::WHITE);
    }

    #[test]
    fn text_is_as_large_as_the_system_asks_up_to_the_largest_allowed() {
        let config = Config::default();
        assert_eq!(config.text_scale_in(0.85), 0.85);
        assert_eq!(config.text_scale_in(1.3), 1.3);
        assert_eq!(config.text_scale_in(3.1), 2.0);
        let fixed = Config {
            largest_text: 1.0,
            ..Config::default()
        };
        assert_eq!(fixed.text_scale_in(1.3), 1.0);
    }

    #[test]
    fn a_tick_reports_the_last_drawn_frame_across_retries() {
        let config = Config {
            max_frames: Some(2),
            ..Config::default()
        };
        let mut session = Session::new(config, Recorder::default(), Waker::new(|| {}));
        let mut renderer = Renderer(FrameStart::Ready);
        let mut frame = |renderer: &mut Renderer| session.frame(renderer, VIEW, &mut |_| {});
        assert!(matches!(
            frame(&mut renderer),
            FrameOutcome::Drawn { more: true }
        ));
        renderer.0 = FrameStart::Retry;
        assert!(matches!(frame(&mut renderer), FrameOutcome::Retry));
        renderer.0 = FrameStart::Skip;
        assert!(matches!(frame(&mut renderer), FrameOutcome::Skipped));
        assert!(matches!(frame(&mut renderer), FrameOutcome::Finished));
        assert!(session.app.0[0].previous.is_none());
        let tick = session.app.0[1];
        assert_eq!(tick.frame, 1);
        let sample = tick.previous.expect("the first frame was drawn");
        assert_eq!(sample.bytes_uploaded, 32);
        assert_eq!(sample.draw_calls, 3);
    }

    fn access(id: u64, inside: Option<usize>, scroll: Option<AccessScroll>) -> Access {
        Access {
            id,
            row: 0,
            frame: [0.0, 0.0, 8.0, 8.0],
            role: scroll.map_or(Role::Text, |_| Role::Scroll),
            label: String::new(),
            value: String::new(),
            hint: String::new(),
            field: None,
            scroll,
            scroller: inside,
            state: AccessState::default(),
            actions: Vec::new(),
            index: None,
        }
    }

    fn scroll(horizontal: bool, scrolled: f64) -> AccessScroll {
        AccessScroll {
            horizontal,
            is_mirrored: false,
            scrolled,
            extent: 100.0,
            can_be_pulled: false,
            rows: None,
        }
    }

    #[test]
    fn an_app_knows_when_an_input_happened_even_if_it_was_busy() {
        struct Times(Vec<Instant>);

        impl App for Times {
            fn start(&mut self, _: &mut Cx) {}

            fn input(&mut self, cx: &mut Cx, _: Input) {
                self.0.push(cx.input_time());
            }
        }

        let mut session = Session::new(Config::default(), Times(vec![]), Waker::new(|| {}));
        let before = Instant::now().checked_sub(Duration::from_millis(80));
        let before = before.expect("the clock runs for longer");
        session.input(VIEW, Input::Cancel, before);
        assert_eq!(session.app.0, [before]);
    }

    #[test]
    fn an_app_gets_all_the_points_of_a_pointer_it_follows_closely() {
        #[derive(Default)]
        struct Pad(Vec<TracePoint>);

        impl App for Pad {
            fn start(&mut self, _: &mut Cx) {}

            fn input(&mut self, cx: &mut Cx, input: Input) {
                if let Input::Down { pointer, .. } = input {
                    cx.follow_closely(pointer);
                }
            }

            fn traced(&mut self, cx: &mut Cx, _: Pointer, points: &[TracePoint]) {
                assert_eq!(cx.input_time(), points[points.len() - 1].time);
                self.0.extend(points);
                cx.request_frame();
            }
        }

        let mut session = Session::new(Config::default(), Pad::default(), Waker::new(|| {}));
        assert_eq!(session.take_followed(), None);
        let (now, pointer) = (Instant::now(), Pointer::Touch(3));
        let [x, y] = [10.0, 20.0];
        session.input(VIEW, Input::Down { x, y, pointer }, now);
        assert_eq!(session.take_followed(), Some(pointer));
        assert_eq!(session.take_followed(), None);
        let points = [1, 2].map(|millis| TracePoint {
            at: [x + millis as f32, y],
            time: now + Duration::from_millis(millis),
        });
        assert!(session.trace(VIEW, pointer, &points));
        assert_eq!(session.app.0, points);
    }

    #[test]
    fn another_screen_is_told_once_with_the_news_it_brings() {
        struct Screens(u64);

        impl App for Screens {
            fn start(&mut self, _: &mut Cx) {}

            fn input(&mut self, cx: &mut Cx, _: Input) {
                self.0 += 1;
                cx.screen_changed();
            }

            fn access(&mut self) -> Vec<Access> {
                vec![access(self.0, None, None)]
            }
        }

        let mut session = Session::new(Config::default(), Screens(0), Waker::new(|| {}));
        assert!(!session.take_screen_change());
        session.input(VIEW, Input::Back, Instant::now());
        let soon = Instant::now();
        assert!(
            session.access_changes(soon).is_some(),
            "news, as a screen came"
        );
        assert!(session.take_screen_change());
        assert!(!session.take_screen_change(), "once");
        session.app.0 -= 1;
        session.input(VIEW, Input::Back, Instant::now());
        let later = soon + Duration::from_millis(200);
        assert!(
            session.access_changes(later).is_some(),
            "though what is read is as it was told"
        );
        assert!(session.take_screen_change());
    }

    #[test]
    fn who_reads_the_screen_is_told_what_changed_and_not_too_often() {
        #[derive(Default)]
        struct Page(Vec<Access>);

        impl App for Page {
            fn start(&mut self, _: &mut Cx) {}

            fn input(&mut self, cx: &mut Cx, _: Input) {
                cx.access_changed();
            }

            fn access(&mut self) -> Vec<Access> {
                self.0.clone()
            }
        }

        let mut session = Session::new(Config::default(), Page::default(), Waker::new(|| {}));
        let start = Instant::now();
        let after = |millis| start + Duration::from_millis(millis);
        assert_eq!(session.access_changes(start), None, "nothing changed");

        session.input(VIEW, Input::Resize, Instant::now());
        let at = after(1).max(Instant::now());
        assert_eq!(session.access_changes(at), Some(&[][..]));
        let after = |millis| at + Duration::from_millis(millis);
        session
            .app
            .0
            .push(access(7, None, Some(scroll(false, 10.0))));
        session.input(VIEW, Input::Resize, Instant::now());
        assert_eq!(
            session.access_changes(after(50)),
            None,
            "it was told a moment ago"
        );
        assert_eq!(session.next_access_change(), Some(after(100)));
        let sent = session.access_changes(after(100)).expect("it is time");
        assert_eq!(sent, [access(7, None, Some(scroll(false, 10.0)))]);

        session.input(VIEW, Input::Resize, Instant::now());
        assert_eq!(
            session.access_changes(after(300)),
            None,
            "the same as it was told"
        );
        assert_eq!(session.next_access_change(), None);
        session.resend_access();
        let at = after(300).max(Instant::now());
        assert!(
            session.access_changes(at).is_some(),
            "for one that just came"
        );
    }

    #[test]
    fn a_page_is_turned_by_the_innermost_scroll_that_goes_that_way() {
        let read = [
            access(1, None, Some(scroll(false, 50.0))),
            access(2, Some(0), Some(scroll(true, 0.0))),
            access(3, Some(1), None),
            access(4, None, None),
        ];
        let turned = |at, across, on| scroller_around(&read, at, across, on).map(|one| one.id);

        assert_eq!(turned(2, None, true), Some(2));
        assert_eq!(turned(2, None, false), Some(1), "the shelf is at its start");
        assert_eq!(turned(2, Some(false), true), Some(1));
        assert_eq!(turned(2, Some(true), false), None);
        assert_eq!(turned(1, None, true), Some(2), "the shelf itself");
        assert_eq!(turned(3, None, true), None);
        assert_eq!(turned(9, None, true), None);
    }

    #[test]
    fn a_shelf_that_is_mirrored_goes_on_to_the_left() {
        let shelf = AccessScroll {
            is_mirrored: true,
            ..scroll(true, 0.0)
        };
        let read = [access(1, None, Some(shelf))];
        let goes = |across, on| scroller_around(&read, 0, across, on).is_some();
        assert!(goes(Some(true), false) && !goes(Some(true), true));
        assert!(goes(None, true) && !goes(None, false), "the next page");
        assert!(shelf.goes_forward(Some(true), false));
    }

    #[test]
    fn content_that_can_be_pulled_goes_back_from_its_start() {
        let pulled = AccessScroll {
            can_be_pulled: true,
            ..scroll(false, 0.0)
        };
        let page = access(1, None, Some(scroll(false, 50.0)));
        let read = [
            page,
            access(2, Some(0), Some(pulled)),
            access(3, Some(1), None),
        ];
        let turned = scroller_around(&read, 2, Some(false), false);
        assert_eq!(turned.map(|one| one.id), Some(2));
    }

    #[test]
    fn the_app_gets_the_shells_waker_to_call_from_any_thread() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU32, Ordering};

        #[derive(Default)]
        struct Keeper(Option<Waker>);

        impl App for Keeper {
            fn start(&mut self, cx: &mut Cx) {
                self.0 = Some(cx.waker());
            }
        }

        let woken = Arc::new(AtomicU32::new(0));
        let counter = Arc::clone(&woken);
        let waker = Waker::new(move || {
            counter.fetch_add(1, Ordering::Relaxed);
        });
        let mut session = Session::new(Config::default(), Keeper::default(), waker);
        session.start(VIEW);
        let kept = session.app.0.clone().expect("the app kept the waker");

        std::thread::spawn(move || kept.wake())
            .join()
            .expect("the thread ran");

        assert_eq!(woken.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn an_app_that_is_woken_asks_for_a_frame_only_if_something_changed() {
        struct Waits(bool);

        impl App for Waits {
            fn start(&mut self, _: &mut Cx) {}

            fn input(&mut self, cx: &mut Cx, input: Input) {
                assert_eq!(input, Input::Woken);
                if self.0 {
                    cx.scene.push_layer();
                }
            }
        }

        for changes in [false, true] {
            let mut session = Session::new(Config::default(), Waits(changes), Waker::new(|| {}));
            session.start(VIEW);
            assert_eq!(session.input(VIEW, Input::Woken, Instant::now()), changes);
        }
    }

    #[test]
    fn the_earliest_frame_asked_for_and_the_last_text_input_are_taken_once() {
        struct Asker(Instant);

        impl App for Asker {
            fn start(&mut self, _: &mut Cx) {}

            fn input(&mut self, cx: &mut Cx, _: Input) {
                cx.request_frame_at(self.0 + Duration::from_millis(500));
                cx.request_frame_at(self.0 + Duration::from_millis(200));
                cx.set_text_input(Some(TextInput {
                    caret: [1.0, 2.0, 1.0, 16.0],
                    frame: [1.0, 2.0, 100.0, 16.0],
                    size: 16.0,
                    state: EditState::default(),
                    keyboard: Keyboard::Text,
                    capitalize: Capitalize::Sentences,
                    return_key: ReturnKey::Return,
                    autocorrect: true,
                    secure: false,
                    multiline: false,
                    read_only: false,
                    menu: None,
                    loupe: None,
                }));
                cx.set_text_input(None);
            }
        }

        let now = Instant::now();
        let mut session = Session::new(Config::default(), Asker(now), Waker::new(|| {}));

        session.input(VIEW, Input::Text("a".into()), Instant::now());

        assert_eq!(
            session.take_frame_at(),
            Some(now + Duration::from_millis(200))
        );
        assert_eq!(session.take_frame_at(), None);
        assert_eq!(session.take_text_input(), Some(None));
        assert_eq!(session.take_text_input(), None);
    }

    #[test]
    fn unbounded_runs_keep_no_frame_samples() {
        let mut session = Session::new(Config::default(), Recorder::default(), Waker::new(|| {}));
        let mut renderer = Renderer(FrameStart::Ready);
        session.frame(&mut renderer, VIEW, &mut |_| {});
        session.frame(&mut renderer, VIEW, &mut |_| {});
        assert!(session.app.0[1].previous.is_some());
        assert!(session.samples.is_empty());
    }
}
