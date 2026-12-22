use std::time::{Duration, Instant};

use aratu_render::{FrameStart, WindowRenderer};
use aratu_scene::{HitArea, Scene};

use crate::native::News;
use crate::stats::{FrameSample, Report};
use crate::trace::{self, within};
use crate::{Access, AccessAction, App, Config, Cx, Input, TextInput, Tick, View, Waker, Wants};

/// How often assistive technologies are told what changed on the screen, at most.
const READING: Duration = Duration::from_millis(100);

/// How a call to `Session::frame` ended.
pub(crate) enum Step {
    Drawn { more: bool },
    Retry,
    Skipped,
    Finished,
}

/// The app, its scene and the bookkeeping of the frame loop, apart from any window system.
pub(crate) struct Session<A> {
    config: Config,
    app: A,
    scene: Scene,
    wants: Wants,
    waker: Waker,
    epoch: Option<Instant>,
    last_frame: Option<Instant>,
    last: Option<FrameSample>,
    frames: u64,
    samples: Vec<FrameSample>,
    told: Option<Vec<Access>>,
    told_at: Option<Instant>,
}

impl<A: App> Session<A> {
    pub(crate) fn new(config: Config, app: A, waker: Waker) -> Self {
        Self {
            config,
            app,
            scene: Scene::new(),
            wants: Wants::default(),
            waker,
            epoch: None,
            last_frame: None,
            last: None,
            frames: 0,
            samples: Vec::new(),
            told: None,
            told_at: None,
        }
    }

    pub(crate) fn config(&self) -> &Config {
        &self.config
    }

    pub(crate) fn report(&self) -> Report {
        Report::new(&self.samples)
    }

    pub(crate) fn start(&mut self, view: View) {
        let mut cx = Cx {
            scene: &mut self.scene,
            view,
            wants: &mut self.wants,
            waker: &self.waker,
        };
        self.app.start(&mut cx);
    }

    #[cfg_attr(
        not(any(target_os = "android", target_vendor = "apple")),
        expect(dead_code, reason = "winit's shell has no app ended out of sight")
    )]
    pub(crate) fn save(&mut self) -> Vec<u8> {
        self.app.save()
    }

    #[cfg_attr(
        not(any(target_os = "android", target_vendor = "apple")),
        expect(dead_code, reason = "winit's shell has no app ended out of sight")
    )]
    pub(crate) fn restore(&mut self, saved: &[u8]) {
        self.app.restore(saved);
    }

    #[cfg_attr(
        not(any(target_os = "android", target_vendor = "apple")),
        expect(dead_code, reason = "winit does not say which link opened the app")
    )]
    pub(crate) fn open(&mut self, link: &str) {
        self.app.open(link);
    }

    /// Hands the input to the app and says whether a frame is now wanted.
    pub(crate) fn input(&mut self, view: View, input: Input) -> bool {
        let _part = trace::part(c"input");
        let mut cx = Cx {
            scene: &mut self.scene,
            view,
            wants: &mut self.wants,
            waker: &self.waker,
        };
        self.app.input(&mut cx, input);
        self.wants.frame || self.scene.is_dirty()
    }

    /// When the app wants its next frame by time, if it asked; asking again replaces it.
    pub(crate) fn take_frame_at(&mut self) -> Option<Instant> {
        self.wants.frame_at.take()
    }

    /// The app's last change to whether it takes text, if it made one.
    pub(crate) fn take_text_input(&mut self) -> Option<Option<TextInput>> {
        self.wants.text_input.take()
    }

    /// The app's last change to whether going back stays inside it, if it made one.
    #[cfg_attr(
        not(any(target_os = "android", target_vendor = "apple")),
        expect(dead_code, reason = "in winit's shell going back never leaves the app")
    )]
    pub(crate) fn take_back(&mut self) -> Option<bool> {
        self.wants.back.take()
    }

    #[cfg_attr(
        not(target_os = "android"),
        expect(dead_code, reason = "only Android lets the user put the keyboard away")
    )]
    pub(crate) fn take_keyboard(&mut self) -> bool {
        std::mem::take(&mut self.wants.keyboard)
    }

    #[cfg_attr(
        not(target_os = "android"),
        expect(dead_code, reason = "only Android has a long press felt")
    )]
    pub(crate) fn take_long_press(&mut self) -> bool {
        std::mem::take(&mut self.wants.long_press)
    }

    /// What assistive technologies read, when it is not what they were last told and it is time.
    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android", test)),
        expect(dead_code, reason = "winit's shell tells readers nothing yet")
    )]
    pub(crate) fn news(&mut self, now: Instant) -> Option<&[Access]> {
        if self.news_at().is_none_or(|at| now < at) {
            return None;
        }
        self.wants.access_changed = false;
        self.told_at = Some(now);
        let read = self.app.access();
        let new = self.told.as_ref() != Some(&read) || self.wants.screen;
        self.told = Some(read);
        self.told.as_deref().filter(|_| new)
    }

    /// Whether the news are of another screen, which a reader goes to the start of; once.
    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android", test)),
        expect(dead_code, reason = "winit's shell tells readers nothing yet")
    )]
    pub(crate) fn take_screen(&mut self) -> bool {
        std::mem::take(&mut self.wants.screen)
    }

    /// When there may be news for assistive technologies; never, when nothing changed.
    pub(crate) fn news_at(&self) -> Option<Instant> {
        let changed = self.wants.access_changed;
        changed.then(|| self.told_at.map_or_else(Instant::now, |at| at + READING))
    }

    /// Has the next news be all there is, for an assistive technology that just came.
    #[cfg_attr(
        not(any(target_os = "android", test)),
        expect(dead_code, reason = "only Android says when one comes")
    )]
    pub(crate) fn tell_again(&mut self) {
        self.wants.access_changed = true;
        (self.told, self.told_at) = (None, None);
    }

    #[cfg_attr(
        not(target_vendor = "apple"),
        expect(dead_code, reason = "only UIKit and AppKit ask when they want")
    )]
    pub(crate) fn access(&mut self) -> Vec<Access> {
        self.app.access()
    }

    /// Hands the app what an assistive technology asks and says whether a frame is wanted.
    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android")),
        expect(dead_code, reason = "winit's shell tells readers nothing yet")
    )]
    pub(crate) fn assist(&mut self, view: View, id: u64, action: AccessAction) -> bool {
        let mut cx = Cx {
            scene: &mut self.scene,
            view,
            wants: &mut self.wants,
            waker: &self.waker,
        };
        self.app.assist(&mut cx, id, action);
        self.wants.frame || self.scene.is_dirty()
    }

    /// The number of the guest that takes what is done at a point, and the point from its corner.
    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android")),
        expect(dead_code, reason = "winit's shell shows no views of the system's")
    )]
    pub(crate) fn guest_at(&mut self, [x, y]: [f32; 2]) -> Option<(u32, [f32; 2])> {
        self.app.guest_at(&self.scene, x, y)
    }

    /// Where what is done goes to each guest, by their numbers.
    #[cfg_attr(
        not(target_os = "android"),
        expect(dead_code, reason = "UIKit and AppKit ask by the point")
    )]
    pub(crate) fn guest_reaches(&mut self) -> Vec<(u32, HitArea)> {
        self.app.guest_reaches(&self.scene)
    }

    /// Draws a frame, with the views that came and left since the last one told to `views` first.
    pub(crate) fn frame(
        &mut self,
        renderer: &mut dyn WindowRenderer,
        view: View,
        views: &mut dyn FnMut(News),
    ) -> Step {
        let _part = trace::part(c"frame");
        let before_acquire = Instant::now();
        match renderer.begin_frame() {
            FrameStart::Ready => {}
            FrameStart::Retry => return Step::Retry,
            FrameStart::Skip => return Step::Skipped,
        }

        let start = Instant::now();
        let tick = Tick {
            frame: self.frames,
            time: start - *self.epoch.get_or_insert(start),
            delta: self.last_frame.map_or(Duration::ZERO, |last| start - last),
            previous: self.last,
        };
        self.last_frame = Some(start);

        self.wants.frame = false;
        let mut cx = Cx {
            scene: &mut self.scene,
            view,
            wants: &mut self.wants,
            waker: &self.waker,
        };
        let animating = within(c"update", || self.app.frame(&mut cx, tick));
        self.wants.views.drain(..).for_each(views);
        let updated = Instant::now();

        let sync = within(c"upload", || renderer.sync(&mut self.scene, view.scale));
        let uploaded = Instant::now();

        let background = self.config.background_in(view.appearance);
        let draw_calls = within(c"encode", || renderer.render(background));
        let encoded = Instant::now();

        within(c"present", || renderer.present());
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
            return Step::Finished;
        }
        let playing = self.scene.is_playing() && !renderer.plays_tracks();
        Step::Drawn {
            more: animating || playing || self.wants.frame || self.scene.is_dirty(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AccessScroll, AccessState, Appearance, EditState, Keyboard, Role, scroll_around};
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
        appearance: crate::Appearance::Light,
        text_scale: 1.0,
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
        assert!(matches!(frame(&mut renderer), Step::Drawn { more: true }));
        renderer.0 = FrameStart::Retry;
        assert!(matches!(frame(&mut renderer), Step::Retry));
        renderer.0 = FrameStart::Skip;
        assert!(matches!(frame(&mut renderer), Step::Skipped));
        assert!(matches!(frame(&mut renderer), Step::Finished));
        assert!(session.app.0[0].previous.is_none());
        let tick = session.app.0[1];
        assert_eq!(tick.frame, 1);
        let sample = tick.previous.expect("the first frame was drawn");
        assert_eq!(sample.bytes_uploaded, 32);
        assert_eq!(sample.draw_calls, 3);
    }

    fn told(id: u64, inside: Option<usize>, scroll: Option<AccessScroll>) -> Access {
        Access {
            id,
            row: 0,
            frame: [0.0, 0.0, 8.0, 8.0],
            role: scroll.map_or(Role::Text, |_| Role::Scroll),
            label: String::new(),
            value: String::new(),
            field: None,
            scroll,
            inside,
            state: AccessState::default(),
            index: None,
        }
    }

    fn goes(across: bool, scrolled: f64) -> Option<AccessScroll> {
        Some(AccessScroll {
            across,
            scrolled,
            extent: 100.0,
            rows: None,
        })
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
                vec![told(self.0, None, None)]
            }
        }

        let mut session = Session::new(Config::default(), Screens(0), Waker::new(|| {}));
        assert!(!session.take_screen());
        session.input(VIEW, Input::Back);
        let soon = Instant::now() + Duration::from_millis(1);
        assert!(session.news(soon).is_some(), "news, as a screen came");
        assert!(session.take_screen());
        assert!(!session.take_screen(), "once");
        session.app.0 -= 1;
        session.input(VIEW, Input::Back);
        let later = soon + Duration::from_millis(200);
        assert!(
            session.news(later).is_some(),
            "though what is read is as it was told"
        );
        assert!(session.take_screen());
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
        assert_eq!(session.news(start), None, "nothing changed");

        session.input(VIEW, Input::Resize);
        let at = after(1).max(Instant::now());
        assert_eq!(session.news(at), Some(&[][..]));
        let after = |millis| at + Duration::from_millis(millis);
        session.app.0.push(told(7, None, goes(false, 10.0)));
        session.input(VIEW, Input::Resize);
        assert_eq!(session.news(after(50)), None, "it was told a moment ago");
        assert_eq!(session.news_at(), Some(after(100)));
        let told_now = session.news(after(100)).expect("it is time");
        assert_eq!(told_now, [told(7, None, goes(false, 10.0))]);

        session.input(VIEW, Input::Resize);
        assert_eq!(session.news(after(300)), None, "the same as it was told");
        assert_eq!(session.news_at(), None);
        session.tell_again();
        let at = after(300).max(Instant::now());
        assert!(session.news(at).is_some(), "for one that just came");
    }

    #[test]
    fn a_page_is_turned_by_the_innermost_scroll_that_goes_that_way() {
        let read = [
            told(1, None, goes(false, 50.0)),
            told(2, Some(0), goes(true, 0.0)),
            told(3, Some(1), None),
            told(4, None, None),
        ];
        let turned = |at, across, on| scroll_around(&read, at, across, on).map(|one| one.id);

        assert_eq!(turned(2, None, true), Some(2));
        assert_eq!(turned(2, None, false), Some(1), "the shelf is at its start");
        assert_eq!(turned(2, Some(false), true), Some(1));
        assert_eq!(turned(2, Some(true), false), None);
        assert_eq!(turned(3, None, true), None);
        assert_eq!(turned(9, None, true), None);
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
            assert_eq!(session.input(VIEW, Input::Woken), changes);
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

        session.input(VIEW, Input::Text("a".into()));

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
