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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use aratu_android::{AndroidApp, Bridge, Choreographer, MainEvent, PollEvent, Window};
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

const MEDIUM_DPI: f32 = 160.0;

aratu_android::on_launch!(Painter::prewarm);

static ACTIVITY: RwLock<Option<AndroidApp>> = RwLock::new(None);

pub(crate) fn set_activity(activity: AndroidApp) {
    if let Ok(mut current) = ACTIVITY.write() {
        *current = Some(activity);
    }
}

pub(crate) fn run(config: Config, app: impl App) -> Result<Report, Error> {
    let activity = ACTIVITY.read().ok().and_then(|current| current.clone());
    let activity = activity.ok_or(Error::NoActivity)?;
    let painter = Painter::start(config.backend)?;
    let clock = Choreographer::new().ok_or(Error::NoActivity)?;
    let woken = Arc::new(AtomicBool::new(false));
    let waker = {
        let (woken, looper) = (woken.clone(), activity.create_waker());
        Waker::new(move || {
            woken.store(true, Ordering::Release);
            looper.wake();
        })
    };
    let mut session = Session::new(config, app, waker);
    let (looper, cue) = (activity.create_waker(), painter.present_trigger());
    let show = move |refresh| cue.keyboard_moved(refresh);
    let bridge = Bridge::connect(&activity, move || looper.wake(), show);
    if let Some(link) = bridge.as_ref().and_then(Bridge::take_first_link) {
        session.open_link(&link);
    }
    let bridge = bridge.map(Arc::new);
    if let Some(bridge) = bridge.clone() {
        painter
            .set_view_placer(move |views| bridge.place_native_views(&to_native_placements(views)));
    }
    let mut runner = Runner {
        activity: activity.clone(),
        bridge,
        clock,
        session,
        window: None,
        painter,
        insets: None,
        bottom_bar: None,
        last_view: None,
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
        can_go_back: false,
        back_swipe: None,
        finger: None,
        started: false,
        running: true,
        input_available: false,
        accent: None,
        wake_at: None,
        is_reader_on: false,
        access_ids: AccessIds::default(),
        surroundings: SurroundingsOfViews::default(),
        touched_view: None,
        views_to_change: Vec::new(),
        failure: None,
        text_scale: 1.0,
        chosen_appearance: chosen_appearance(),
    };
    runner.update_appearance();
    runner.text_scale = runner
        .bridge
        .as_ref()
        .map_or(1.0, |bridge| bridge.font_scale());
    while runner.running {
        activity.poll_events(runner.poll_timeout(), |event| {
            if let PollEvent::Main(event) = event {
                runner.handle_main_event(&event);
            }
        });
        runner.take_input();
        runner.take_java_events();
        if woken.swap(false, Ordering::Acquire) {
            runner.dispatch(Input::Woken);
        }
        if runner.is_due() {
            runner.run_due();
        }
        runner.follow_choice_of_appearance();
        runner.begin_frame_if_due();
        runner.send_access_changes();
    }
    runner.close();
    match runner.failure {
        Some(error) => Err(error),
        None => Ok(runner.session.report()),
    }
}

fn is_light(Rgba([red, green, blue, _]): Rgba) -> bool {
    let brightness = 299 * u32::from(red) + 587 * u32::from(green) + 114 * u32::from(blue);
    brightness > 127_500
}

struct Runner<A> {
    activity: AndroidApp,
    bridge: Option<Arc<Bridge>>,
    clock: Choreographer,
    session: Session<A>,
    window: Option<Window>,
    painter: Painter,
    insets: Option<[i32; 4]>,
    bottom_bar: Option<i32>,
    last_view: Option<View>,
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
    can_go_back: bool,
    back_swipe: Option<BackSwipe>,
    finger: Option<[f32; 2]>,
    started: bool,
    running: bool,
    input_available: bool,
    accent: Option<char>,
    wake_at: Option<Instant>,
    is_reader_on: bool,
    access_ids: AccessIds,
    surroundings: SurroundingsOfViews,
    touched_view: Option<u32>,
    views_to_change: Vec<NativeViewChange>,
    failure: Option<Error>,
    text_scale: f32,
    chosen_appearance: Option<Appearance>,
}

impl<A: App> Runner<A> {
    fn poll_timeout(&self) -> Option<Duration> {
        let news_at = self
            .session
            .next_access_change()
            .filter(|_| self.has_screen_reader());
        let next = [self.wake_at, news_at].into_iter().flatten().min();
        let next = next
            .map(|next| next.saturating_duration_since(Instant::now()) + Duration::from_millis(1));
        next.into_iter().chain(self.time_until_frame()).min()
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
        let density = self.activity.config().density();
        density.map_or(1.0, |dpi| dpi as f32 / MEDIUM_DPI)
    }

    fn insets_in(&self, [width, height]: [i32; 2]) -> [i32; 4] {
        self.insets.unwrap_or_else(|| {
            let rect = self.activity.content_rect();
            if rect.right > rect.left && rect.bottom > rect.top {
                [
                    rect.left,
                    rect.top,
                    width - rect.right,
                    height - rect.bottom,
                ]
            } else {
                [0; 4]
            }
        })
    }

    fn system_appearance(&self) -> Appearance {
        if aratu_android::is_dark(&self.activity) {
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
        if let Some(bridge) = &self.bridge {
            bridge.set_appearance(appearance == Appearance::Dark, is_light(background));
        }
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
        let mut covered = self.insets_in(size.map(|side| side as i32));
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
            text_scale: self.session.config().text_scale_in(self.text_scale),
            drawn_ahead: drawn_ahead(self.session.config().backend, size)
                .map(|side| side as f32 / scale),
        }
    }

    fn handle_main_event(&mut self, event: &MainEvent) {
        match event {
            MainEvent::InitWindow { .. } => self.open(),
            MainEvent::TerminateWindow { .. } => self.close(),
            MainEvent::WindowResized { .. } | MainEvent::ContentRectChanged { .. } => {
                self.resize();
            }
            MainEvent::ConfigChanged { .. } => {
                self.update_appearance();
                if let Some(bridge) = &self.bridge {
                    self.text_scale = bridge.font_scale();
                }
                self.resize();
            }
            MainEvent::RedrawNeeded { .. } => {
                self.resize();
                self.draw();
                self.painter.wait_for_frame();
            }
            MainEvent::InputAvailable => self.input_available = true,
            MainEvent::Start | MainEvent::Pause => {
                self.dispatch(Input::AppState(AppState::Inactive));
            }
            MainEvent::Resume { loader, .. } => {
                if !self.started
                    && let Some(saved) = loader.load()
                {
                    self.session.restore_state(&saved);
                }
                self.dispatch(Input::AppState(AppState::Active));
                if !self.started {
                    self.start_before_the_window();
                }
            }
            MainEvent::SaveState { saver, .. } if self.started => {
                aratu_android::save_state(saver, &self.session.save_state());
            }
            MainEvent::Stop => self.dispatch(Input::AppState(AppState::Hidden)),
            MainEvent::LowMemory => self.dispatch(Input::LowMemory),
            MainEvent::Destroy => self.running = false,
            _ => {}
        }
    }

    // The system takes a while to make the window. The first frame is drawn meanwhile.
    fn start_before_the_window(&mut self) {
        let expected = self
            .bridge
            .as_ref()
            .and_then(|bridge| bridge.expected_window());
        let Some((size, insets)) = expected else {
            return;
        };
        if size.contains(&0) || !self.painter.await_window(size) {
            return;
        }
        self.insets.get_or_insert(insets);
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
        let Some(window) = Window::of(&self.activity) else {
            return;
        };
        if let Some(bridge) = self.bridge.clone() {
            self.painter
                .on_first_frame(move || bridge.first_frame_shown());
        }
        let bridge = self.bridge.as_ref();
        let highest_rate = bridge.map_or(0.0, |bridge| bridge.highest_refresh_rate());
        self.painter.attach_window(window.clone(), highest_rate);
        let view = self.view(window.size());
        self.window = Some(window);
        self.start(view);
        self.draw_in(view);
    }

    fn close(&mut self) {
        self.finish_keyboard();
        if self.window.take().is_some() {
            self.painter.detach_window();
        }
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
            FrameOutcome::Finished => {
                self.running = false;
                if let Some(bridge) = &self.bridge {
                    bridge.leave_app();
                }
            }
        }
        self.apply_requests();
    }
}
