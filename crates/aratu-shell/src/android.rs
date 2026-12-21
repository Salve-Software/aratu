//! The shell in an Android activity: its window, a frame per vsync, touches, keys and text.

mod painter;

use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use aratu_android::input::{
    Axis, InputEvent, KeyAction, KeyEvent, KeyMapChar, Keycode, MotionAction, MotionEvent, Source,
};
use aratu_android::{
    AndroidApp, Bridge, Choreographer, Edit, Event, InputStatus, MainEvent, PollEvent, Window,
};
use aratu_render::WindowRenderer;
use aratu_scene::Rgba;
use aratu_wgpu::{Prepared, WindowBackend};

use self::painter::Painter;
use crate::mirror::Mirror;
use crate::session::{Session, Step};
use crate::stats::Report;
use crate::{
    App, Config, EditState, Error, Input, Insets, Key, Keyboard, Modifiers, Pointer, TextInput,
    View, Waker,
};

const WHEEL_LINE: f32 = 40.0;
/// Pixels per point at the density the system calls medium.
const MEDIUM_DPI: f32 = 160.0;

/// The activity to run in; opening the app again gives the process a new one.
static ACTIVITY: RwLock<Option<AndroidApp>> = RwLock::new(None);

pub(crate) fn set_activity(activity: AndroidApp) {
    if let Ok(mut current) = ACTIVITY.write() {
        *current = Some(activity);
    }
}

pub(crate) fn run(config: Config, app: impl App) -> Result<Report, Error> {
    let activity = ACTIVITY.read().ok().and_then(|current| current.clone());
    let activity = activity.ok_or(Error::NoActivity)?;
    let gpu = Standby::prepare();
    let clock = Choreographer::new().ok_or(Error::NoActivity)?;
    let woken = std::sync::Arc::new(AtomicBool::new(false));
    let waker = {
        let (woken, looper) = (woken.clone(), activity.create_waker());
        Waker::new(move || {
            woken.store(true, Ordering::Release);
            looper.wake();
        })
    };
    let session = Session::new(config, app, waker);
    let looper = activity.create_waker();
    let bridge = Bridge::connect(&activity, move || looper.wake());
    if let Some(bridge) = &bridge {
        bridge.set_dark_icons(is_light(session.config().background));
    }
    let mut runner = Runner {
        activity: activity.clone(),
        bridge,
        clock,
        session,
        gfx: None,
        standby: gpu,
        edges: None,
        mirror: Mirror::default(),
        back: false,
        started: false,
        running: true,
        has_input: false,
        touch: None,
        accent: None,
        wake_at: None,
        failure: None,
    };
    while runner.running {
        activity.poll_events(runner.patience(), |event| {
            if let PollEvent::Main(event) = event {
                runner.follow(&event);
            }
        });
        runner.take_input();
        runner.hear();
        if woken.swap(false, Ordering::Acquire) || runner.is_due() {
            runner.ask_for_frame();
        }
        if runner.clock.take_tick() {
            runner.draw();
        }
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

/// The window's surface while the system keeps one, and what draws in it.
struct Gfx {
    window: Window,
    painter: Painter,
}

/// What draws while there is no window: being made on another thread, or kept from the last one.
enum Standby {
    Coming(JoinHandle<Result<Prepared, aratu_wgpu::Error>>),
    Kept(Box<Prepared>),
    None,
}

impl Standby {
    fn prepare() -> Self {
        let thread = std::thread::Builder::new().name("aratu-gpu".into());
        thread.spawn(Prepared::new).map_or(Self::None, Self::Coming)
    }

    /// Shows in `window` with what was prepared, or starts over if that does not work out.
    fn attach(self, window: &Window) -> Result<Painter, aratu_wgpu::Error> {
        let [width, height] = window.size();
        let prepared = match self {
            Self::Coming(thread) => thread.join().ok().and_then(Result::ok),
            Self::Kept(prepared) => Some(*prepared),
            Self::None => None,
        };
        let attached =
            prepared.map(|prepared| WindowBackend::attach(prepared, window.clone(), width, height));
        Painter::start(match attached {
            Some(Ok(backend)) => backend,
            _ => WindowBackend::new(window.clone(), width, height)?,
        })
    }
}

struct Runner<A> {
    activity: AndroidApp,
    bridge: Option<Bridge>,
    clock: Choreographer,
    session: Session<A>,
    gfx: Option<Gfx>,
    standby: Standby,
    edges: Option<[i32; 4]>,
    mirror: Mirror,
    back: bool,
    started: bool,
    running: bool,
    has_input: bool,
    touch: Option<i32>,
    accent: Option<char>,
    wake_at: Option<Instant>,
    failure: Option<Error>,
}

impl<A: App> Runner<A> {
    /// How long to wait for something to happen; for ever, when nothing is due.
    fn patience(&self) -> Option<Duration> {
        let left = self.wake_at?.saturating_duration_since(Instant::now());
        Some(left + Duration::from_millis(1))
    }

    fn is_due(&mut self) -> bool {
        self.wake_at.take_if(|at| *at <= Instant::now()).is_some()
    }

    fn scale(&self) -> f32 {
        let density = self.activity.config().density();
        density.map_or(1.0, |dpi| dpi as f32 / MEDIUM_DPI)
    }

    /// What the system covers at the left, top, right and bottom of the window, in pixels.
    fn covered(&self, [width, height]: [i32; 2]) -> [i32; 4] {
        self.edges.unwrap_or_else(|| {
            let rect = self.activity.content_rect();
            match rect.right > rect.left && rect.bottom > rect.top {
                true => [
                    rect.left,
                    rect.top,
                    width - rect.right,
                    height - rect.bottom,
                ],
                false => [0; 4],
            }
        })
    }

    fn view(&self, window: &Window) -> View {
        let size = window.size();
        let scale = self.scale();
        let [width, height] = size.map(|side| side as f32 / scale);
        let covered = self.covered(size.map(|side| side as i32));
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
        }
    }

    fn follow(&mut self, event: &MainEvent) {
        match event {
            MainEvent::InitWindow { .. } => self.open(),
            MainEvent::TerminateWindow { .. } => self.close(),
            MainEvent::WindowResized { .. }
            | MainEvent::ConfigChanged { .. }
            | MainEvent::ContentRectChanged { .. } => self.resize(),
            MainEvent::RedrawNeeded { .. } => {
                self.resize();
                self.draw();
                if let Some(gfx) = &self.gfx {
                    gfx.painter.finish();
                }
            }
            MainEvent::InputAvailable => self.has_input = true,
            MainEvent::Destroy => self.running = false,
            _ => {}
        }
    }

    /// The system gave the activity a surface, at its start or when it comes back.
    fn open(&mut self) {
        let Some(window) = Window::of(&self.activity) else {
            return;
        };
        let view = self.view(&window);
        if !std::mem::replace(&mut self.started, true) {
            self.session.start(view);
        }
        match std::mem::replace(&mut self.standby, Standby::None).attach(&window) {
            Ok(painter) => {
                self.gfx = Some(Gfx { window, painter });
                self.draw();
            }
            Err(error) => {
                self.failure = Some(error.into());
                self.running = false;
            }
        }
    }

    /// Lets go of the surface before the system takes it, and keeps what draws for the next one.
    fn close(&mut self) {
        if let Some(gfx) = self.gfx.take() {
            let kept = gfx.painter.stop().map(Box::new);
            self.standby = kept.map_or(Standby::None, Standby::Kept);
        }
    }

    fn resize(&mut self) {
        let Some(gfx) = &mut self.gfx else { return };
        let [width, height] = gfx.window.size();
        gfx.painter.resize(width, height);
        self.dispatch(Input::Resize);
    }

    /// Asks for the next refresh, to bring a frame then.
    fn ask_for_frame(&self) {
        self.clock.request();
        if let Some(gfx) = &self.gfx {
            gfx.painter.owe();
        }
    }

    fn dispatch(&mut self, input: Input) {
        let Some(gfx) = &self.gfx else { return };
        let view = self.view(&gfx.window);
        if self.session.input(view, input) {
            self.ask_for_frame();
        }
        self.settle();
    }

    fn draw(&mut self) {
        let Some(mut gfx) = self.gfx.take() else {
            return;
        };
        let view = self.view(&gfx.window);
        let step = self.session.frame(&mut gfx.painter, view);
        if gfx.painter.is_gone() {
            self.failure = Some(aratu_wgpu::Error::Lost.into());
            self.running = false;
        }
        self.gfx = Some(gfx);
        match step {
            Step::Drawn { more: true } | Step::Retry => self.ask_for_frame(),
            Step::Drawn { more: false } | Step::Skipped => {}
            Step::Finished => {
                self.running = false;
                if let Some(bridge) = &self.bridge {
                    bridge.leave();
                }
            }
        }
        self.settle();
    }

    /// Carries out what the app asked during its last call.
    fn settle(&mut self) {
        if let Some(at) = self.session.take_frame_at() {
            self.wake_at = Some(self.wake_at.map_or(at, |earlier| earlier.min(at)));
        }
        let back = self.session.take_back();
        let input = self.session.take_text_input();
        let keyboard = self.session.take_keyboard();
        self.back = back.unwrap_or(self.back);
        let Some(bridge) = &self.bridge else { return };
        if let Some(inside) = back {
            bridge.set_goes_back(inside);
        }
        match input {
            Some(Some(input)) => {
                if let Some(input) = self.mirror.follow(&input) {
                    bridge.edit(&edit(input), input_type(input.keyboard, input.secure));
                }
            }
            Some(None) => {
                self.mirror.close();
                bridge.stop_editing();
            }
            None => {}
        }
        if keyboard {
            bridge.show_keyboard();
        }
    }

    /// Goes back in the app, or out of it when nothing in it leads back.
    fn go_back(&mut self) {
        match (&self.bridge, self.back) {
            (Some(bridge), false) => bridge.leave(),
            _ => self.dispatch(Input::Back),
        }
    }

    /// Passes on what the activity's Java side heard since the last time.
    fn hear(&mut self) {
        let events = match &self.bridge {
            Some(bridge) => bridge.take_events(),
            None => return,
        };
        for event in events {
            let input = match event {
                Event::Edges(edges) => {
                    self.edges = Some(edges);
                    Input::Resize
                }
                Event::Edited(edit) => {
                    let state = EditState::from_utf16(edit.text, edit.selection, edit.composing);
                    self.mirror.heard(&state);
                    Input::Edit(state)
                }
                Event::Submitted => Input::Key {
                    key: Key::Enter,
                    modifiers: Modifiers::default(),
                },
                Event::Back => Input::Back,
            };
            self.dispatch(input);
        }
    }

    fn take_input(&mut self) {
        if !std::mem::take(&mut self.has_input) {
            return;
        }
        let activity = self.activity.clone();
        let Ok(mut events) = activity.input_events_iter() else {
            return;
        };
        while events.next(|event| match event {
            InputEvent::MotionEvent(motion) => self.hear_motion(motion),
            InputEvent::KeyEvent(key) => self.hear_key(key),
            _ => InputStatus::Unhandled,
        }) {}
    }

    /// Follows one pointer, the first that went down.
    fn hear_motion(&mut self, event: &MotionEvent) -> InputStatus {
        let scale = self.scale();
        let at = |index: usize| {
            let pointer = event.pointer_at_index(index);
            (pointer.x() / scale, pointer.y() / scale)
        };
        let id = |index: usize| Some(event.pointer_at_index(index).pointer_id());
        let pointer = match event.source() {
            Source::Mouse => Pointer::Mouse,
            _ => Pointer::Touch,
        };
        let input = match event.action() {
            MotionAction::Down => {
                self.touch = id(0);
                let (x, y) = at(0);
                Input::Down { x, y, pointer }
            }
            MotionAction::Move => {
                let Some(index) = (0..event.pointer_count()).find(|at| id(*at) == self.touch)
                else {
                    return InputStatus::Handled;
                };
                let (x, y) = at(index);
                Input::Move { x, y, pointer }
            }
            MotionAction::Up | MotionAction::PointerUp => {
                let index = event.pointer_index();
                if self.touch != id(index) {
                    return InputStatus::Handled;
                }
                self.touch = None;
                let (x, y) = at(index);
                Input::Up { x, y, pointer }
            }
            MotionAction::Cancel => {
                self.touch = None;
                Input::Cancel
            }
            MotionAction::Scroll => {
                let (x, y) = at(0);
                let wheel = event.pointer_at_index(0);
                Input::Scroll {
                    x,
                    y,
                    dx: wheel.axis_value(Axis::Hscroll) * WHEEL_LINE,
                    dy: wheel.axis_value(Axis::Vscroll) * WHEEL_LINE,
                }
            }
            _ => return InputStatus::Unhandled,
        };
        self.dispatch(input);
        InputStatus::Handled
    }

    fn hear_key(&mut self, event: &KeyEvent) -> InputStatus {
        let code = event.key_code();
        let state = event.meta_state();
        let modifiers = Modifiers {
            shift: state.shift_on(),
            alt: state.alt_on(),
            command: state.ctrl_on(),
        };
        let named = key_of(code);
        let typed = match named {
            Some(_) => None,
            None => self.character(event),
        };
        if named.is_none() && typed.is_none() && code != Keycode::Back {
            return InputStatus::Unhandled;
        }
        if event.action() == KeyAction::Up {
            return InputStatus::Handled;
        }
        match (named, typed) {
            (Some(key), _) => self.dispatch(Input::Key { key, modifiers }),
            (None, Some(KeyMapChar::Unicode(typed))) => {
                let typed = self.accented(event.device_id(), typed);
                self.hear_character(typed, modifiers);
            }
            (None, Some(KeyMapChar::CombiningAccent(accent))) => self.accent = Some(accent),
            _ => self.go_back(),
        }
        InputStatus::Handled
    }

    /// What a key of a hardware keyboard types, with what is held; a shortcut is its bare letter.
    fn character(&self, event: &KeyEvent) -> Option<KeyMapChar> {
        let keys = self.activity.device_key_character_map(event.device_id());
        let mut state = event.meta_state();
        if state.ctrl_on() {
            state.0 = 0;
        }
        match keys.ok()?.get(event.key_code(), state).ok()? {
            KeyMapChar::None => None,
            typed => Some(typed),
        }
    }

    /// The letter with the accent a dead key left waiting, if the keyboard puts the two together.
    fn accented(&mut self, device: i32, letter: char) -> char {
        let accent = self.accent.take();
        let keys = self.activity.device_key_character_map(device).ok();
        accent
            .zip(keys)
            .and_then(|(accent, keys)| keys.get_dead_char(accent, letter).ok().flatten())
            .unwrap_or(letter)
    }

    fn hear_character(&mut self, typed: char, modifiers: Modifiers) {
        if modifiers.command {
            self.dispatch(Input::Key {
                key: Key::Character(typed),
                modifiers,
            });
        } else if !typed.is_control() {
            self.dispatch(Input::Text(typed.into()));
        }
    }
}

fn key_of(code: Keycode) -> Option<Key> {
    Some(match code {
        Keycode::Del => Key::Backspace,
        Keycode::ForwardDel => Key::Delete,
        Keycode::DpadLeft => Key::Left,
        Keycode::DpadRight => Key::Right,
        Keycode::DpadUp => Key::Up,
        Keycode::DpadDown => Key::Down,
        Keycode::MoveHome => Key::Home,
        Keycode::MoveEnd => Key::End,
        Keycode::Enter | Keycode::NumpadEnter => Key::Enter,
        Keycode::Escape => Key::Escape,
        Keycode::Tab => Key::Tab,
        _ => return None,
    })
}

fn edit(input: &TextInput) -> Edit {
    Edit {
        text: input.state.text.clone(),
        selection: input.state.selection_in_utf16(),
        composing: None,
    }
}

/// `android.text.InputType` for a field: its class, its variation and its flags.
fn input_type(keyboard: Keyboard, secure: bool) -> i32 {
    const TEXT: i32 = 0x1;
    const NUMBER: i32 = 0x2;
    const PHONE: i32 = 0x3;
    const CAPITALIZE_SENTENCES: i32 = 0x4000;
    const CORRECT: i32 = 0x8000;
    const DECIMAL: i32 = 0x2000;
    const URI: i32 = 0x10;
    const EMAIL: i32 = 0x20;
    const PASSWORD: i32 = 0x80;
    const NUMERIC_PASSWORD: i32 = 0x10;
    match (keyboard, secure) {
        (Keyboard::Number, true) => NUMBER | NUMERIC_PASSWORD,
        (_, true) => TEXT | PASSWORD,
        (Keyboard::Text, false) => TEXT | CAPITALIZE_SENTENCES | CORRECT,
        (Keyboard::Number, false) => NUMBER,
        (Keyboard::Decimal, false) => NUMBER | DECIMAL,
        (Keyboard::Phone, false) => PHONE,
        (Keyboard::Email, false) => TEXT | EMAIL,
        (Keyboard::Url, false) => TEXT | URI,
    }
}
