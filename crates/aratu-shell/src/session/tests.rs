use super::*;
use crate::{
    AccessScroll, AccessState, Appearance, Autofill, Capitalize, EditState, Keyboard, ReturnKey,
    Role, scroller_around,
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

#[cfg(not(any(target_os = "ios", target_os = "android")))]
#[test]
fn a_window_opens_no_smaller_than_it_may_get() {
    let opens = |size, min_size| {
        let config = Config {
            size,
            min_size,
            ..Config::default()
        };
        config.size_to_open_with()
    };
    assert_eq!(opens((300.0, 200.0), None), (300.0, 200.0));
    assert_eq!(opens((300.0, 200.0), Some((400.0, 100.0))), (400.0, 200.0));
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
        role_name: "",
        label: String::new(),
        value: String::new(),
        hint: String::new(),
        field: None,
        scroll,
        scroller: inside,
        state: AccessState::default(),
        actions: Vec::new(),
        index: None,
        column: None,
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
        columns: 1,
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
    let turned = |id, across, on| scroller_around(&read, id, across, on).map(|one| one.id);

    assert_eq!(turned(3, None, true), Some(2));
    assert_eq!(turned(3, None, false), Some(1), "the shelf is at its start");
    assert_eq!(turned(3, Some(false), true), Some(1));
    assert_eq!(turned(3, Some(true), false), None);
    assert_eq!(turned(2, None, true), Some(2), "the shelf itself");
    assert_eq!(turned(4, None, true), None);
    assert_eq!(turned(9, None, true), None, "one that has gone");
}

#[test]
fn a_shelf_that_is_mirrored_goes_on_to_the_left() {
    let shelf = AccessScroll {
        is_mirrored: true,
        ..scroll(true, 0.0)
    };
    let read = [access(1, None, Some(shelf))];
    let goes = |across, on| scroller_around(&read, 1, across, on).is_some();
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
    let turned = scroller_around(&read, 3, Some(false), false);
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
                node: 0,
                number: None,
                autofill: Autofill::Off,
                caret: [1.0, 2.0, 1.0, 16.0],
                frame: [1.0, 2.0, 100.0, 16.0],
                size: 16.0,
                state: EditState::default(),
                keyboard: Keyboard::Text,
                button: None,
                capitalize: Capitalize::Sentences,
                return_key: ReturnKey::Return,
                autocorrect: true,
                secure: false,
                multiline: false,
                read_only: false,
                styled: None,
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
