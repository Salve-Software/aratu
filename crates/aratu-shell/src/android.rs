//! The shell of an Android activity.

mod access;
mod back_swipe;
mod events;
mod frames;
mod input;
mod keyboard;
mod keyboard_drag;
mod native_views;
mod painter;
mod requests;

use aratu_render::WindowRenderer;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use aratu_android::{
    ActivityEvent, Bridge, Choreographer, Configuration, Event, Guest, NextTurn, ThreadRole,
    Window, WindowEvent, give_turn, start_only_threads_that_work,
};
use aratu_scene::Rgba;

use crate::access_ids::AccessIds;
use crate::back_swipe::BackSwipe;
use crate::editor_mirror::EditorMirror;
use crate::finger_trails::FingerTrails;
use crate::frame_pacer::{Begin, FramePacer};
use crate::keyboard_animation::RefreshPeriod;
use crate::keyboard_drag::KeyboardDrag;
use crate::native::NativeViewChange;
use crate::session::{FrameOutcome, Session};
use crate::stats::Report;
use crate::surroundings::SurroundingsOfViews;
use crate::{
    App, AppState, Appearance, Config, Error, Input, Insets, View, Waker, chosen_appearance,
};
use keyboard::MovingKeyboard;
use native_views::to_native_placements;
use painter::{Painter, drawn_ahead};

aratu_android::on_launch!(Painter::prewarm);

pub(crate) fn run(config: Config, app: impl App + 'static) -> Result<Report, Error> {
    let bridge = Bridge::of_this_thread().ok_or(Error::NoActivity)?;
    start_only_threads_that_work();
    take_role_of_thread(&bridge, AppState::Active);
    let mut runner = Runner::new(bridge.clone(), config, app)?;
    let outcome = Rc::clone(&runner.outcome);
    runner.update_appearance();
    runner.start_before_the_window();
    let ran = bridge.run(Box::new(runner));
    ran.map_err(|_| Error::NoActivity)?;
    outcome.take().unwrap_or_else(|| Ok(Report::default()))
}

// As the system does with the main thread.
fn take_role_of_thread(bridge: &Bridge, state: AppState) {
    if bridge.is_on_main_thread() {
        return;
    }
    let role = if state == AppState::Hidden {
        ThreadRole::Works
    } else {
        ThreadRole::Draws
    };
    role.take();
}

// On the main thread `run` has returned long before.
fn tell_outcome(outcome: Result<Report, Error>) {
    match outcome {
        Ok(report) => println!("{}", report.to_json()),
        Err(error) => eprintln!("aratu: {error}"),
    }
}

fn is_light(Rgba([red, green, blue, _]): Rgba) -> bool {
    let brightness = 299 * u32::from(red) + 587 * u32::from(green) + 114 * u32::from(blue);
    brightness > 127_500
}

struct Runner<A> {
    bridge: Bridge,
    configuration: Configuration,
    events: Vec<Event>,
    woken: Arc<AtomicBool>,
    clock: Choreographer,
    session: Session<A>,
    window: Option<Window>,
    painter: Painter,
    insets: Option<[i32; 4]>,
    bottom_bar: Option<i32>,
    last_view: Option<View>,
    drawn_size: Option<[u32; 2]>,
    begin: Option<Begin>,
    is_frame_wanted: bool,
    pacer: FramePacer,
    trails: FingerTrails,
    keyboard: Option<MovingKeyboard>,
    keyboard_drag: Option<KeyboardDrag>,
    thrown_at: Option<f32>,
    drawn_for: Instant,
    refresh_period: RefreshPeriod,
    mirror: EditorMirror,
    back_swipe: Option<BackSwipe>,
    finger: Option<[f32; 2]>,
    started: bool,
    was_in_front: bool,
    running: bool,
    wake_at: Option<Instant>,
    is_reader_on: bool,
    access_ids: AccessIds,
    surroundings: SurroundingsOfViews,
    touched_view: Option<u32>,
    views_to_change: Vec<NativeViewChange>,
    failure: Option<Error>,
    outcome: Rc<Cell<Option<Result<Report, Error>>>>,
    chosen_appearance: Option<Appearance>,
}

impl<A: App> Guest for Runner<A> {
    fn take_turn(&mut self) -> NextTurn {
        self.take_events();
        if self.woken.swap(false, Ordering::Acquire) {
            self.dispatch(Input::Woken);
        }
        if self.is_due() {
            self.run_due();
        }
        self.follow_choice_of_appearance();
        self.begin_frame_if_due();
        self.send_access_changes();
        if self.running {
            self.next_turn()
        } else {
            NextTurn::Never
        }
    }

    fn end(mut self: Box<Self>) {
        self.close();
        let report = self.session.report();
        self.session.end();
        let outcome = self.failure.take().map_or(Ok(report), Err);
        let is_limited = self.session.config().max_frames.is_some();
        if !self.bridge.is_on_main_thread() {
            self.outcome.set(Some(outcome));
        } else if is_limited || outcome.is_err() {
            tell_outcome(outcome);
        }
    }
}

impl<A: App> Runner<A> {
    fn new(bridge: Bridge, config: Config, app: A) -> Result<Self, Error> {
        let painter = Painter::start(config.backend)?;
        let clock = Choreographer::new(give_turn).ok_or(Error::NoActivity)?;
        let woken = Arc::new(AtomicBool::new(false));
        let waker = {
            let (woken, wake) = (Arc::clone(&woken), bridge.waker());
            Waker::new(move || {
                woken.store(true, Ordering::Release);
                wake();
            })
        };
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
            configuration: bridge.configuration(),
            bridge,
            events: Vec::new(),
            woken,
            clock,
            session,
            window: None,
            painter,
            insets: None,
            bottom_bar: None,
            last_view: None,
            drawn_size: None,
            begin: None,
            is_frame_wanted: false,
            pacer: FramePacer::default(),
            trails: FingerTrails::default(),
            keyboard: None,
            keyboard_drag: None,
            thrown_at: None,
            drawn_for: Instant::now(),
            refresh_period: RefreshPeriod::default(),
            mirror: EditorMirror::default(),
            back_swipe: None,
            finger: None,
            started: false,
            was_in_front: false,
            running: true,
            wake_at: None,
            is_reader_on: false,
            access_ids: AccessIds::default(),
            surroundings: SurroundingsOfViews::default(),
            touched_view: None,
            views_to_change: Vec::new(),
            failure: None,
            outcome: Rc::default(),
            chosen_appearance: chosen_appearance(),
        })
    }

    fn next_turn(&self) -> NextTurn {
        let news_at = self.session.next_access_change();
        let news_at = news_at.filter(|_| self.has_screen_reader());
        let times = [self.wake_at, news_at, self.next_frame_at()];
        let next = times.into_iter().flatten().min();
        next.map_or(NextTurn::WhenCalled, NextTurn::At)
    }

    fn is_due(&mut self) -> bool {
        self.wake_at.take_if(|at| *at <= Instant::now()).is_some()
    }

    fn run_due(&mut self) {
        match self.window {
            Some(_) => self.request_frame(),
            None => self.dispatch(Input::Woken),
        }
    }

    fn scale(&self) -> f32 {
        self.configuration.display_scale
    }

    fn system_appearance(&self) -> Appearance {
        if self.configuration.is_dark {
            Appearance::Dark
        } else {
            Appearance::Light
        }
    }

    fn appearance(&self) -> Appearance {
        let config = self.session.config();
        config.appearance_in(self.system_appearance())
    }

    fn update_appearance(&self) {
        let appearance = self.appearance();
        let background = self.session.config().background_in(appearance);
        let is_dark = appearance == Appearance::Dark;
        self.bridge.set_appearance(is_dark, is_light(background));
    }

    fn follow_choice_of_appearance(&mut self) {
        let choice = chosen_appearance();
        if std::mem::replace(&mut self.chosen_appearance, choice) != choice {
            self.update_appearance();
            self.resize();
        }
    }

    fn view(&self, size: [u32; 2]) -> View {
        let scale = self.scale();
        let [width, height] = size.map(|side| side as f32 / scale);
        let mut covered = self.insets.unwrap_or_default();
        let bottom_bar = self.bottom_bar.unwrap_or(covered[3]);
        if let Some(moving) = &self.keyboard {
            covered[3] = moving.inset_at(self.drawn_for);
        }
        let [left, top, right, bottom] = covered.map(|pixels| pixels.max(0) as f32 / scale);
        View {
            width,
            height,
            scale,
            safe_area: Insets {
                top,
                right,
                bottom,
                left,
            },
            bottom_bar: bottom_bar.max(0) as f32 / scale,
            appearance: self.appearance(),
            text_scale: self
                .session
                .config()
                .text_scale_in(self.configuration.font_scale),
            drawn_ahead: drawn_ahead(self.session.config().backend, size)
                .map(|side| side as f32 / scale),
        }
    }

    fn configure(&mut self) {
        self.configuration = self.bridge.configuration();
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
        let is_drawn = self.window.as_ref().map(Window::size) == self.drawn_size;
        if std::mem::take(&mut self.is_frame_wanted) || !is_drawn {
            self.draw();
        }
        let bridge = self.bridge.clone();
        self.painter.once_shown(move || bridge.window_drawn());
    }

    fn handle_activity_event(&mut self, event: ActivityEvent) {
        let state = match event {
            ActivityEvent::Resumed => {
                self.was_in_front = true;
                AppState::Active
            }
            ActivityEvent::Started if !self.was_in_front => return,
            ActivityEvent::Started | ActivityEvent::Paused => AppState::Inactive,
            ActivityEvent::Stopped => AppState::Hidden,
            ActivityEvent::StateNeeded => return self.save_state(),
            ActivityEvent::Destroyed => {
                self.running = false;
                return;
            }
        };
        take_role_of_thread(&self.bridge, state);
        self.dispatch(Input::AppState(state));
    }

    fn save_state(&mut self) {
        let saved = if self.started {
            self.session.save_state()
        } else {
            self.bridge.saved_state().unwrap_or_default()
        };
        self.bridge.save_state(saved);
    }

    // The system takes a while to make the window. The first frame is drawn meanwhile.
    fn start_before_the_window(&mut self) {
        let Some((size, insets)) = self.bridge.expected_window() else {
            return;
        };
        self.insets = Some(insets);
        if size.contains(&0) || !self.painter.await_window(size) {
            return;
        }
        let view = self.view(size);
        self.start(view);
        self.draw_in(view);
    }

    fn start(&mut self, view: View) {
        self.last_view = Some(view);
        if !std::mem::replace(&mut self.started, true) {
            self.session.start(view);
        }
    }

    fn open(&mut self) {
        let highest_rate = self.bridge.highest_refresh_rate();
        let painter = &self.painter;
        self.window = self.bridge.with_window(|window| {
            painter.attach_window(window.clone(), highest_rate);
            window.clone()
        });
        if let Some(window) = &self.window {
            let view = self.view(window.size());
            self.start(view);
            self.draw_in(view);
        }
    }

    fn close(&mut self) {
        self.finish_keyboard();
        (self.window, self.drawn_size) = (None, None);
        self.painter.window_taker().take_window();
    }

    fn resize(&mut self) {
        let Some(window) = &self.window else { return };
        let [width, height] = window.size();
        self.painter.resize(width, height);
        self.dispatch(Input::Resize);
    }

    fn dispatch(&mut self, input: Input) {
        self.dispatch_at(input, Instant::now());
    }

    fn current_view(&mut self) -> Option<View> {
        let size = self.window.as_ref().map(Window::size);
        let view = size.map(|size| self.view(size));
        self.last_view = view.or(self.last_view);
        self.last_view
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
        if let Some(window) = &self.window {
            self.draw_in(self.view(window.size()));
        }
    }

    fn draw_in(&mut self, view: View) {
        let began = self.pacer.frame_began(Instant::now());
        if self.trails.is_any_followed_closely() || !self.painter.draws_with_gpu() {
            self.painter.time_frame(began);
        }
        let views = &mut self.views_to_change;
        let mut on_change = |change| views.push(change);
        let step = self.session.frame(&mut self.painter, view, &mut on_change);
        self.drawn_size = self.window.as_ref().map(Window::size);
        if self.window.is_some() {
            self.update_native_views();
            self.update_surroundings(matches!(step, FrameOutcome::Drawn { more: false }));
        }
        if let Some(error) = self.painter.failure() {
            self.failure = Some(error);
            self.running = false;
        }
        match step {
            FrameOutcome::Drawn { more: true } => self.request_next_frame(),
            FrameOutcome::Retry => self.request_frame(),
            FrameOutcome::Drawn { more: false } | FrameOutcome::Skipped => {}
            FrameOutcome::Finished => self.running = false,
        }
        self.apply_requests();
    }
}
