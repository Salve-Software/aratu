use std::time::{Duration, Instant};

use aratu_metal::uikit::{
    self, AccessItem, FieldKind, FieldText, Geometry, Host, Standing, TouchPhase,
};
use aratu_metal::{AdaptiveBackend, FrameClock, LayerBackend, SurfaceBackend, WindowBackend};
use aratu_render::WindowRenderer;
use raw_window_handle::RawWindowHandle;

use crate::mirror::{Aid, Mirror};
use crate::session::{Session, Step};
use crate::stats::Report;
use crate::{
    Access, AccessAction, App, Appearance, Backend, Config, EditState, Error, Input, Insets, Key,
    Keyboard, Life, Modifiers, Pointer, Role, TextInput, View, Waker, scroll_around,
};

/// The `UIKeyboardType` of a kind of field.
fn keyboard_type(keyboard: Keyboard) -> isize {
    match keyboard {
        Keyboard::Text => 0,
        Keyboard::Url => 3,
        Keyboard::Number => 4,
        Keyboard::Phone => 5,
        Keyboard::Email => 7,
        Keyboard::Decimal => 8,
    }
}

/// Whether a `UIAccessibilityScrollDirection` is across, if it says, and has the content go on.
fn page_of(direction: isize) -> (Option<bool>, bool) {
    match direction {
        1 => (Some(true), false),
        2 => (Some(true), true),
        3 => (Some(false), false),
        4 => (Some(false), true),
        5 => (None, true),
        _ => (None, false),
    }
}

/// Edits a field, or none any more, and shows what helps with it: UIKit tells the host meanwhile.
fn show_editing(edit: Option<Option<TextInput>>, aids: Vec<Aid>) {
    match edit {
        Some(Some(input)) => {
            let field = FieldText {
                text: input.state.text.clone(),
                selection: input.state.selection_in_utf16(),
                composing: None,
            };
            let kind = FieldKind {
                keyboard: keyboard_type(input.keyboard),
                corrects: input.keyboard == Keyboard::Text && !input.secure,
                secure: input.secure,
                multiline: input.multiline,
                read_only: input.read_only,
            };
            uikit::edit(&field, kind, input.frame, input.size);
        }
        Some(None) => uikit::stop_editing(),
        None => {}
    }
    for aid in aids {
        match aid {
            Aid::Menu(Some(area)) => uikit::show_menu(area),
            Aid::Menu(None) => uikit::hide_menu(),
            Aid::Loupe(Some(caret)) => uikit::show_loupe(caret),
            Aid::Loupe(None) => uikit::hide_loupe(),
        }
    }
}

struct State<A> {
    session: Session<A>,
    renderer: Option<Box<dyn WindowRenderer>>,
    clock: Option<FrameClock>,
    view: View,
    mirror: Mirror,
    back: bool,
    news_at: Option<Instant>,
    drawn_at: Option<Instant>,
    owed_at: Option<Instant>,
}

impl<A: App> State<A> {
    /// Brings a frame: with the next refresh, or by itself while the clock is at rest.
    fn schedule(&mut self) {
        let Some(clock) = &self.clock else { return };
        let last = self.drawn_at;
        match last.map_or(Some(Duration::ZERO), |drawn| clock.wait_after(drawn)) {
            None => clock.set_running(true),
            Some(Duration::ZERO) => self.tick(),
            Some(wait) => self.owe(wait),
        }
    }

    /// Has the clock tick while frames follow one another, and owes one until it does.
    fn go_on(&mut self) {
        let Some(clock) = &self.clock else { return };
        clock.set_running(true);
        if let Some(wait) = clock.wait_after(Instant::now()) {
            self.owe(wait);
        }
    }

    fn owe(&mut self, wait: Duration) {
        let at = Instant::now() + wait;
        if self.owed_at.is_none_or(|owed| at < owed) {
            self.owed_at = Some(at);
            uikit::frame_after(wait);
        }
    }

    fn rest(&self) {
        if let Some(clock) = &self.clock {
            clock.set_running(false);
        }
    }

    /// Sets the wake-up the app asked for, and shows or hides the keyboard as it asked.
    fn settle(&mut self) {
        if let Some(at) = self.session.take_frame_at() {
            uikit::wake_after(at.saturating_duration_since(Instant::now()));
        }
        let input = self.session.take_text_input();
        let aids = input.as_ref();
        let aids = aids.map(|input| self.mirror.follow_aids(input.as_ref()).collect());
        let aids: Vec<Aid> = aids.unwrap_or_default();
        let edit = match input {
            Some(Some(input)) => self.mirror.follow(&input).map(|input| Some(input.clone())),
            Some(None) => {
                self.mirror.close();
                Some(None)
            }
            None => None,
        };
        if edit.is_some() || !aids.is_empty() {
            uikit::after_host(move || show_editing(edit, aids));
        }
        if let Some(inside) = self.session.take_back() {
            self.back = inside;
        }
        self.read_out();
    }

    /// Has who asks what is read get it anew when it changed, and tells VoiceOver in good time.
    fn read_out(&mut self) {
        let Some(at) = self.session.news_at() else {
            return;
        };
        uikit::access_changed();
        if !uikit::is_read_aloud() {
            return;
        }
        let now = Instant::now();
        if self.session.news(now).is_some() {
            match self.session.take_screen() {
                true => uikit::screen_changed(),
                false => uikit::read_again(),
            }
        } else if at > now && self.news_at != Some(at) {
            self.news_at = Some(at);
            uikit::wake_after(at - now);
        }
    }

    fn assist(&mut self, id: u64, action: AccessAction) {
        let view = self.view;
        if self.session.assist(view, id, action) {
            self.schedule();
        }
        self.settle();
    }

    fn deliver(&mut self, input: Input) {
        let view = self.view;
        if self.session.input(view, input) {
            self.schedule();
        }
        self.settle();
    }

    /// Draws a frame, and keeps the clock running while there is more or the keyboard moves.
    fn tick(&mut self) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let step = self.session.frame(renderer.as_mut(), self.view);
        (self.drawn_at, self.owed_at) = (Some(Instant::now()), None);
        self.settle();
        match step {
            Step::Drawn { more: true } | Step::Retry => self.go_on(),
            Step::Drawn { .. } | Step::Skipped if uikit::keyboard_moves() => self.go_on(),
            Step::Drawn { more: false } | Step::Skipped => self.rest(),
            Step::Finished => {
                println!("{}", self.session.report().to_json());
                std::process::exit(0);
            }
        }
    }
}

fn create_renderer(
    backend: Backend,
    view: RawWindowHandle,
    width: u32,
    height: u32,
) -> Result<Box<dyn WindowRenderer>, aratu_metal::Error> {
    Ok(match backend {
        Backend::Metal => Box::new(WindowBackend::new(view, width, height)?),
        Backend::Surface => Box::new(SurfaceBackend::new(view, width, height)?),
        Backend::Layers => Box::new(LayerBackend::new(view, width, height)?),
        Backend::Auto | Backend::Adaptive | Backend::Wgpu => {
            Box::new(AdaptiveBackend::new(view, width, height)?)
        }
    })
}

fn view_of(geometry: Geometry, config: &Config) -> View {
    let [top, right, bottom, left] = geometry.safe_area;
    View {
        width: geometry.width as f32 / geometry.scale,
        height: geometry.height as f32 / geometry.scale,
        scale: geometry.scale,
        safe_area: Insets {
            top,
            right,
            bottom,
            left,
        },
        appearance: config.appearance_in(match geometry.dark {
            true => Appearance::Dark,
            false => Appearance::Light,
        }),
        text_scale: config.text_scale_in(geometry.text_scale),
    }
}

impl<A: App> Host for State<A> {
    fn has_dark(&self) -> bool {
        self.session.config().dark_background.is_some()
    }

    fn attached(&mut self, view: RawWindowHandle, geometry: Geometry) {
        let backend = self.session.config().backend;
        self.renderer = match create_renderer(backend, view, geometry.width, geometry.height) {
            Ok(renderer) => Some(renderer),
            Err(error) => {
                eprintln!("aratu: {error}");
                std::process::exit(1);
            }
        };
        self.clock = FrameClock::new(view, uikit::refresh);
        self.view = view_of(geometry, self.session.config());
        let view = self.view;
        self.session.start(view);
        self.schedule();
    }

    fn resized(&mut self, geometry: Geometry) {
        self.view = view_of(geometry, self.session.config());
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.resize(geometry.width, geometry.height);
        }
        let view = self.view;
        self.session.input(view, Input::Resize);
        self.tick();
    }

    fn slides(&self) -> bool {
        let renderer = self.renderer.as_ref();
        renderer.is_some_and(|renderer| renderer.slides())
    }

    fn touch(&mut self, phase: TouchPhase, finger: u32, x: f32, y: f32) {
        let pointer = Pointer::Touch(finger);
        let input = match phase {
            TouchPhase::Began => Input::Down { x, y, pointer },
            TouchPhase::Moved => Input::Move { x, y, pointer },
            TouchPhase::Ended => Input::Up { x, y, pointer },
            TouchPhase::Cancelled => Input::Cancel,
        };
        let view = self.view;
        if self.session.input(view, input) {
            self.schedule();
        }
        self.settle();
    }

    fn refreshed(&mut self) {
        self.tick();
    }

    fn woken(&mut self) {
        self.schedule();
    }

    fn frame_due(&mut self) {
        if self.owed_at.take_if(|at| *at <= Instant::now()).is_some() {
            self.schedule();
        }
    }

    fn edited(&mut self, field: FieldText) {
        let edit = EditState::from_utf16(field.text, field.selection, field.composing);
        self.mirror.heard(&edit);
        self.deliver(Input::Edit(edit));
    }

    fn menu_closed(&mut self) {
        self.mirror.menu_closed();
        self.deliver(Input::MenuClosed);
    }

    fn finished(&mut self, submitted: bool) {
        let key = match submitted {
            true => Key::Enter,
            false => Key::Escape,
        };
        let modifiers = Modifiers {
            command: submitted,
            ..Modifiers::default()
        };
        self.deliver(Input::Key { key, modifiers });
    }

    fn access(&mut self) -> Vec<AccessItem> {
        const BUTTON: u64 = 1;
        const PICKED: u64 = 1 << 3;
        const OFF: u64 = 1 << 8;
        const STEPS: u64 = 1 << 12;
        let traits = |access: &Access| {
            let role = match access.role {
                Role::Button => BUTTON,
                Role::Image => 1 << 2,
                Role::Text => 1 << 6,
                Role::Header => 1 << 16,
                Role::TextField | Role::Scroll => 0,
            };
            let state = access.state;
            let role = match state.steps {
                true => role & !BUTTON | STEPS,
                false => role,
            };
            let toggles = state.checked.map_or(0, |_| uikit::toggle_trait());
            let off = if state.off { OFF } else { 0 };
            role | toggles | off | if state.picked { PICKED } else { 0 }
        };
        let mut read = self.session.access();
        read.retain(|access| access.scroll.is_none());
        read.into_iter()
            .map(|access| AccessItem {
                id: access.id,
                row: access.row,
                frame: access.frame,
                traits: traits(&access),
                label: access.label,
                value: match access.state.checked {
                    Some(on) => String::from(if on { "1" } else { "0" }),
                    None => access.value,
                },
            })
            .collect()
    }

    fn step(&mut self, id: u64, up: bool) {
        self.assist(id, AccessAction::Step(up));
    }

    fn back(&mut self) -> bool {
        let inside = self.back;
        if inside {
            self.deliver(Input::Back);
        }
        inside
    }

    fn activate(&mut self, id: u64) -> bool {
        self.assist(id, AccessAction::Activate);
        true
    }

    fn reach(&mut self, id: u64) {
        self.assist(id, AccessAction::Reveal);
    }

    fn turn_page(&mut self, at: usize, direction: isize) -> bool {
        let (across, on) = page_of(direction);
        let read = self.session.access();
        let elements = read.iter().enumerate();
        let mut elements = elements.filter(|(_, access)| access.scroll.is_none());
        let around = elements.nth(at);
        let scroll = around.and_then(|(at, _)| scroll_around(&read, at, across, on));
        let Some(id) = scroll.map(|scroll| scroll.id) else {
            return false;
        };
        self.assist(
            id,
            match on {
                true => AccessAction::PageOn,
                false => AccessAction::PageBack,
            },
        );
        true
    }

    fn stands(&mut self, standing: Standing) {
        self.deliver(Input::Life(match standing {
            Standing::Active => Life::Active,
            Standing::Inactive => Life::Inactive,
            Standing::Hidden => Life::Hidden,
        }));
        if let (Standing::Hidden, Some(renderer)) = (standing, &mut self.renderer) {
            renderer.release();
        }
    }

    fn short_of_memory(&mut self) {
        self.deliver(Input::LowMemory);
    }

    fn save(&mut self) -> Vec<u8> {
        self.session.save()
    }

    fn restore(&mut self, saved: &[u8]) {
        self.session.restore(saved);
    }

    fn opened(&mut self, link: &str) {
        self.session.open(link);
        self.schedule();
    }
}

pub(crate) fn run(config: Config, app: impl App + 'static) -> Result<Report, Error> {
    let state = State {
        session: Session::new(config, app, Waker::new(aratu_metal::uikit::wake)),
        renderer: None,
        clock: None,
        view: View {
            width: 0.0,
            height: 0.0,
            scale: 1.0,
            safe_area: Insets::default(),
            appearance: Appearance::Light,
            text_scale: 1.0,
        },
        mirror: Mirror::default(),
        back: false,
        news_at: None,
        drawn_at: None,
        owed_at: None,
    };
    aratu_metal::uikit::run(Box::new(state))
}
