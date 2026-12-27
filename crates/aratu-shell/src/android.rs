//! The shell of an Android activity.

mod access;
mod back_swipe;
mod events;
mod frames;
mod input;
mod keyboard;
mod keyboard_drag;
mod life;
mod native_views;
mod painter;
mod place;
mod requests;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use aratu_android::{
    Bridge, Choreographer, Event, Guest, NextTurn, WindowEvent, start_only_threads_that_work,
};
use aratu_render::WindowRenderer;
use aratu_scene::Rgba;

use crate::editor_mirror::EditorMirror;
use crate::finger_trails::FingerTrails;
use crate::session::{FrameOutcome, Session};
use crate::stats::Report;
use crate::{App, AppState, Appearance, Config, Error, Input, View, Waker};
use access::ScreenReader;
use back_swipe::BackGesture;
use frames::Frames;
use keyboard::SoftKeyboard;
use life::{Life, take_role_of_thread};
use native_views::{NativeViews, to_native_placements};
use painter::Painter;
use place::Place;

aratu_android::on_launch!(Painter::prewarm);

pub(crate) fn run(config: Config, app: impl App + 'static) -> Result<Report, Error> {
    let bridge = Bridge::of_this_thread().ok_or(Error::NoActivity)?;
    let wakes = Wakes::of(&bridge);
    run_in(&bridge, config, app, wakes)
}

/// Opens an app in the activity of this thread, as one of several there. `start` makes it, and gets its
/// waker. It is the current one of the thread from then on.
#[cfg(feature = "hosted")]
pub fn open_in_activity<A: App + 'static>(
    start: impl FnOnce(Waker) -> Result<(Config, A), Error>,
) -> Result<(), Error> {
    let bridge = Bridge::of_this_thread().ok_or(Error::NoActivity)?;
    let wakes = Wakes::of(&bridge);
    let (config, app) = start(wakes.waker.clone())?;
    run_in(&bridge, config, app, wakes).map(drop)
}

fn run_in(
    bridge: &Bridge,
    config: Config,
    app: impl App + 'static,
    wakes: Wakes,
) -> Result<Report, Error> {
    start_only_threads_that_work();
    take_role_of_thread(bridge, AppState::Active);
    let mut runner = Runner::new(bridge.clone(), config, app, wakes)?;
    let outcome = runner.life.outcome();
    runner.update_appearance();
    runner.draw_while_the_window_is_made();
    let ran = bridge.run(Box::new(runner));
    ran.map_err(|_| Error::NoActivity)?;
    outcome.take().unwrap_or_else(|| Ok(Report::default()))
}

struct Wakes {
    waker: Waker,
    is_woken: Arc<AtomicBool>,
}

impl Wakes {
    fn of(bridge: &Bridge) -> Self {
        let is_woken = Arc::new(AtomicBool::new(false));
        let (told, wake) = (Arc::clone(&is_woken), bridge.waker());
        let waker = Waker::new(move || {
            told.store(true, Ordering::Release);
            wake();
        });
        Self { waker, is_woken }
    }
}

fn is_light(Rgba([red, green, blue, _]): Rgba) -> bool {
    let brightness = 299 * u32::from(red) + 587 * u32::from(green) + 114 * u32::from(blue);
    brightness > 127_500
}

struct Runner<A> {
    bridge: Bridge,
    events: Vec<Event>,
    is_woken: Arc<AtomicBool>,
    wake_at: Option<Instant>,
    session: Session<A>,
    painter: Painter,
    life: Life,
    place: Place,
    frames: Frames,
    trails: FingerTrails,
    keyboard: SoftKeyboard,
    mirror: EditorMirror,
    back: BackGesture,
    reader: ScreenReader,
    native_views: NativeViews,
}

impl<A: App> Guest for Runner<A> {
    fn take_turn(&mut self) -> NextTurn {
        self.take_events();
        if self.is_woken.swap(false, Ordering::Acquire) {
            self.dispatch(Input::Woken);
        }
        if self.is_due() {
            self.run_due();
        }
        self.follow_choice_of_appearance();
        self.begin_frame_if_due();
        self.send_access_changes();
        if self.life.goes_on {
            self.next_turn()
        } else {
            NextTurn::Never
        }
    }

    #[cfg(feature = "hosted")]
    fn set_current(&mut self, is_current: bool) {
        self.session.set_current(is_current);
    }

    fn end(mut self: Box<Self>) {
        self.close();
        self.end_session();
    }
}

impl<A: App> Runner<A> {
    fn new(bridge: Bridge, config: Config, app: A, wakes: Wakes) -> Result<Self, Error> {
        let Wakes { waker, is_woken } = wakes;
        let painter = Painter::start(config.backend)?;
        let own = bridge.clone();
        let clock = Choreographer::new(move || own.give_turn()).ok_or(Error::NoActivity)?;
        let mut session = Session::new(config, app, waker);
        if let Some(link) = bridge.take_first_link() {
            session.open_link(&link);
        }
        if let Some(saved) = bridge.saved_state() {
            session.restore_state(&saved);
        }
        let (cue, taker) = (painter.present_trigger(), painter.window_taker());
        bridge.on_keyboard_frame(move |refresh| cue.keyboard_moved(refresh));
        bridge.on_window_lost(move || taker.take_window());
        let views = bridge.clone();
        painter.set_view_placer(move |placements| {
            views.place_native_views(&to_native_placements(placements));
        });
        Ok(Self {
            life: Life::new(),
            place: Place::new(bridge.configuration()),
            bridge,
            events: Vec::new(),
            is_woken,
            wake_at: None,
            session,
            painter,
            frames: Frames::new(clock),
            trails: FingerTrails::default(),
            keyboard: SoftKeyboard::new(),
            mirror: EditorMirror::default(),
            back: BackGesture::default(),
            reader: ScreenReader::default(),
            native_views: NativeViews::default(),
        })
    }

    fn next_turn(&self) -> NextTurn {
        let news_at = self.session.next_access_change();
        let news_at = news_at.filter(|_| self.has_screen_reader());
        let times = [self.wake_at, news_at, self.frames.next_at()];
        let next = times.into_iter().flatten().min();
        next.map_or(NextTurn::WhenCalled, NextTurn::At)
    }

    fn is_due(&mut self) -> bool {
        self.wake_at.take_if(|at| *at <= Instant::now()).is_some()
    }

    fn run_due(&mut self) {
        match self.place.window {
            Some(_) => self.request_frame(),
            None => self.dispatch(Input::Woken),
        }
    }

    fn scale(&self) -> f32 {
        self.place.scale()
    }

    fn appearance(&self) -> Appearance {
        self.place.appearance(self.session.config())
    }

    fn update_appearance(&self) {
        let appearance = self.appearance();
        let background = self.session.config().background_in(appearance);
        let is_dark = appearance == Appearance::Dark;
        self.bridge.set_appearance(is_dark, is_light(background));
    }

    fn follow_choice_of_appearance(&mut self) {
        if self.place.has_another_choice_of_appearance() {
            self.update_appearance();
            self.resize();
        }
    }

    fn view(&self, size: [u32; 2]) -> View {
        let config = self.session.config();
        self.place.view(size, config, self.keyboard.inset())
    }

    fn configure(&mut self) {
        self.place.configuration = self.bridge.configuration();
        self.session.set_preferences(self.place.preferences());
        self.update_appearance();
        self.resize();
    }

    fn handle_window_event(&mut self, event: WindowEvent) {
        match event {
            WindowEvent::Came => self.open(),
            WindowEvent::Resized => self.resize(),
            WindowEvent::RedrawNeeded => self.draw_for_the_system(),
            WindowEvent::Went => self.close(),
        }
    }

    fn draw_for_the_system(&mut self) {
        self.resize();
        let is_drawn = self.place.size() == self.place.drawn_size;
        if self.frames.take_wanted() || !is_drawn {
            self.draw();
        }
        let bridge = self.bridge.clone();
        self.painter.once_shown(move || bridge.window_drawn());
    }

    fn open(&mut self) {
        let highest_rate = self.bridge.highest_refresh_rate();
        let painter = &self.painter;
        self.place.window = self.bridge.with_window(|window| {
            painter.attach_window(window.clone(), highest_rate);
            window.clone()
        });
        if let Some(size) = self.place.size() {
            let view = self.view(size);
            self.start(view);
            self.draw_in(view);
        }
    }

    fn close(&mut self) {
        self.finish_keyboard();
        (self.place.window, self.place.drawn_size) = (None, None);
        self.painter.window_taker().take_window();
    }

    fn resize(&mut self) {
        let Some([width, height]) = self.place.size() else {
            return;
        };
        self.painter.resize(width, height);
        self.dispatch(Input::Resize);
    }

    fn dispatch(&mut self, input: Input) {
        self.dispatch_at(input, Instant::now());
    }

    fn current_view(&mut self) -> Option<View> {
        let view = self.place.size().map(|size| self.view(size));
        self.place.keep_view(view)
    }

    fn dispatch_at(&mut self, input: Input, time: Instant) {
        let Some(view) = self.current_view() else {
            return;
        };
        if self.session.input(view, input, time) {
            self.request_frame();
        }
        self.apply_requests();
    }

    fn draw(&mut self) {
        if let Some(size) = self.place.size() {
            self.draw_in(self.view(size));
        }
    }

    fn draw_in(&mut self, view: View) {
        let began = self.frames.began(Instant::now());
        if self.trails.is_any_followed_closely() || !self.painter.draws_with_gpu() {
            self.painter.time_frame(began);
        }
        let views = &mut self.native_views.to_change;
        let mut on_change = |change| views.push(change);
        let step = self.session.frame(&mut self.painter, view, &mut on_change);
        self.place.drawn_size = self.place.size();
        if self.place.drawn_size.is_some() {
            self.update_native_views();
            self.update_surroundings(matches!(step, FrameOutcome::Drawn { more: false }));
        }
        if let Some(error) = self.painter.failure() {
            self.life.fail(error);
        }
        match step {
            FrameOutcome::Drawn { more: true } => self.request_next_frame(),
            FrameOutcome::Retry => self.request_frame(),
            FrameOutcome::Drawn { more: false } | FrameOutcome::Skipped => {}
            FrameOutcome::Finished => self.life.goes_on = false,
        }
        self.apply_requests();
    }
}
