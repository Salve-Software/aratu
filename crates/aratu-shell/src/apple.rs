//! The shell on Apple systems: the app's one view, whether UIKit or AppKit has it.

#[cfg(target_os = "ios")]
mod ios;
mod keys;
#[cfg(target_os = "macos")]
mod macos;

use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_metal::host::{
    self, AccessItem, AccessRole, AppState, FieldText, Geometry, Host, KeyPress, TouchPhase,
};
use aratu_metal::{
    AdaptiveBackend, FrameClock, LayerBackend, MountedView, SceneView, SurfaceBackend,
    WindowBackend,
};
use aratu_render::WindowRenderer;
use raw_window_handle::RawWindowHandle;

use crate::mirror::Mirror;
use crate::session::{Session, Step};
use crate::{
    Access, AccessAction, App, Appearance, Backend, Config, EditState, Error, Input, Insets, Key,
    Life, Modifiers, Pointer, Role, View, Waker, scroll_around,
};

/// How long after the last frame the renderer is told to rest.
const CALM: Duration = Duration::from_secs(1);

#[cfg(target_os = "ios")]
use ios as system;
#[cfg(target_os = "macos")]
use macos as system;

pub(crate) use system::run;

struct State<A> {
    session: Session<A>,
    renderer: Option<Box<dyn WindowRenderer>>,
    stage: Option<Rc<SceneView>>,
    clock: Option<FrameClock>,
    view: View,
    mirror: Mirror,
    back: bool,
    hidden: bool,
    drawn_at: Option<Instant>,
    owed_at: Option<Instant>,
    wake_at: Option<Instant>,
    news_at: Option<Instant>,
    calm_at: Option<Instant>,
}

/// Has a time be told when it comes, unless an earlier one is on its way.
fn tell_at(told: &mut Option<Instant>, at: Instant) {
    if told.is_none_or(|told| at < told) {
        *told = Some(at);
        host::start_timer(at.saturating_duration_since(Instant::now()));
    }
}

impl<A: App> State<A> {
    fn new(config: Config, app: A) -> Self {
        Self {
            session: Session::new(config, app, Waker::new(host::wake)),
            renderer: None,
            stage: None,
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
            hidden: false,
            drawn_at: None,
            owed_at: None,
            wake_at: None,
            news_at: None,
            calm_at: None,
        }
    }

    /// Brings a frame: with the next refresh, or by itself while the clock is at rest.
    fn schedule(&mut self) {
        let Some(clock) = &self.clock else {
            return tell_at(&mut self.owed_at, Instant::now());
        };
        let last = self.drawn_at;
        match last.map_or(Some(Duration::ZERO), |drawn| clock.delay_after(drawn)) {
            None => clock.set_running(true),
            Some(Duration::ZERO) => self.tick(),
            Some(wait) => tell_at(&mut self.owed_at, Instant::now() + wait),
        }
    }

    /// Has the clock tick while frames follow one another, and owes one until it does.
    fn go_on(&mut self) {
        let wait = match &self.clock {
            Some(clock) => {
                clock.set_running(true);
                clock.delay_after(Instant::now())
            }
            None => Some(Duration::ZERO),
        };
        if let Some(wait) = wait {
            tell_at(&mut self.owed_at, Instant::now() + wait);
        }
    }

    fn rest(&mut self) {
        if let Some(clock) = &self.clock {
            clock.set_running(false);
        }
        tell_at(&mut self.calm_at, Instant::now() + CALM);
    }

    /// Has the renderer rest too, unless a frame came in the meantime.
    fn calm_down(&mut self) {
        if self.hidden {
            return;
        }
        let calm = self.drawn_at.map(|drawn| drawn + CALM);
        if let Some(calm) = calm.filter(|calm| *calm > Instant::now()) {
            return tell_at(&mut self.calm_at, calm);
        }
        if self
            .renderer
            .as_mut()
            .is_some_and(|renderer| renderer.enter_idle())
        {
            self.tick();
        }
    }

    /// Carries out what the app asked during its last call: a later frame and text input.
    fn settle(&mut self) {
        if let Some(at) = self.session.take_frame_at() {
            tell_at(&mut self.wake_at, at);
        }
        if let Some(input) = self.session.take_text_input() {
            system::follow(&mut self.mirror, input);
        }
        if let Some(inside) = self.session.take_back() {
            self.back = inside;
        }
        self.read_out();
    }

    /// Has who asks what is read get it anew when it changed, and tells readers in good time.
    fn read_out(&mut self) {
        let Some(at) = self.session.news_at() else {
            return;
        };
        system::access_changed();
        if !system::is_screen_reader_on() {
            return;
        }
        let now = Instant::now();
        if self.session.news(now).is_some() {
            match self.session.take_screen() {
                true => system::announce_screen(),
                false => system::announce_changes(),
            }
        } else if at > now {
            tell_at(&mut self.news_at, at);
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
        let stage = self.stage.as_ref();
        let step = (self.session).frame(renderer.as_mut(), self.view, &mut |(number, view)| {
            if let Some(stage) = stage {
                stage.set_native_view(number, view);
            }
        });
        (self.drawn_at, self.owed_at) = (Some(Instant::now()), None);
        self.settle();
        match step {
            Step::Drawn { more: true } | Step::Retry => self.go_on(),
            Step::Drawn { .. } | Step::Skipped if system::is_keyboard_moving() => self.go_on(),
            Step::Drawn { more: false } | Step::Skipped => self.rest(),
            Step::Finished => system::end(Ok(self.session.report())),
        }
    }
}

/// What draws, and where the app's views go, if it can show them.
type Drawing = (Box<dyn WindowRenderer>, Option<Rc<SceneView>>);

fn create_renderer(
    backend: Backend,
    view: RawWindowHandle,
    width: u32,
    height: u32,
) -> Result<Drawing, Error> {
    Ok(match backend {
        Backend::Metal => (Box::new(WindowBackend::new(view, width, height)?), None),
        Backend::Surface => (Box::new(SurfaceBackend::new(view, width, height)?), None),
        Backend::Layers => {
            let backend = LayerBackend::new(view, width, height)?;
            let stage = backend.scene_view();
            (Box::new(backend), stage)
        }
        Backend::Auto | Backend::Adaptive => {
            let backend = AdaptiveBackend::new(view, width, height)?;
            let stage = backend.scene_view();
            (Box::new(backend), stage)
        }
        Backend::Wgpu => return Err(Error::WgpuUnavailable),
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

fn kind_of(access: &Access) -> AccessRole {
    match access.role {
        Role::TextField => AccessRole::Field,
        _ if access.state.steps => AccessRole::Slider,
        _ if access.state.checked.is_some() => AccessRole::Toggle,
        Role::Button => AccessRole::Button,
        Role::Header => AccessRole::Header,
        Role::Image => AccessRole::Image,
        Role::Text | Role::Scroll => AccessRole::Text,
        Role::Guest(number) => AccessRole::Guest(number),
    }
}

impl<A: App> Host for State<A> {
    fn supports_dark_mode(&self) -> bool {
        self.session.config().dark_background.is_some()
    }

    fn attached(&mut self, view: RawWindowHandle, geometry: Geometry) {
        self.clock = FrameClock::new(view, system::refresh);
        let backend = match self.session.config().backend {
            Backend::Wgpu => Backend::Wgpu,
            _ if self.clock.is_none() => Backend::Metal,
            chosen => chosen,
        };
        match create_renderer(backend, view, geometry.width, geometry.height) {
            Ok((renderer, stage)) => (self.renderer, self.stage) = (Some(renderer), stage),
            Err(error) => return system::end(Err(error)),
        }
        self.view = view_of(geometry, self.session.config());
        let view = self.view;
        self.session.start(view);
        self.tick();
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

    fn vsync(&mut self) {
        self.tick();
    }

    fn woken(&mut self) {
        self.deliver(Input::Woken);
    }

    fn timer_fired(&mut self) {
        let now = Instant::now();
        let came = |at: &mut Option<Instant>| at.take_if(|at| *at <= now).is_some();
        if came(&mut self.news_at) {
            self.read_out();
        }
        let (owed, woken) = (came(&mut self.owed_at), came(&mut self.wake_at));
        if came(&mut self.calm_at) {
            self.calm_down();
        }
        match owed && self.clock.is_none() {
            true => self.tick(),
            false if woken && self.hidden => self.deliver(Input::Woken),
            false if owed || woken => self.schedule(),
            false => {}
        }
    }

    fn animates_with_keyboard(&self) -> bool {
        let renderer = self.renderer.as_ref();
        renderer.is_some_and(|renderer| renderer.follows_animations())
    }

    fn touch(&mut self, phase: TouchPhase, finger: Option<u32>, x: f32, y: f32) {
        let pointer = finger.map_or(Pointer::Mouse, Pointer::Touch);
        self.deliver(match phase {
            TouchPhase::Began => Input::Down { x, y, pointer },
            TouchPhase::Moved => Input::Move { x, y, pointer },
            TouchPhase::Ended => Input::Up { x, y, pointer },
            TouchPhase::Cancelled => Input::Cancel,
        });
    }

    fn guest_at(&mut self, at: [f32; 2]) -> Option<(MountedView, [f32; 2])> {
        let (number, at) = self.session.guest_at(at)?;
        Some((self.guest(number)?, at))
    }

    fn guest(&mut self, number: u32) -> Option<MountedView> {
        self.stage.as_ref()?.native_view(number)
    }

    fn scrolled(&mut self, [x, y]: [f32; 2], [dx, dy]: [f32; 2]) {
        self.deliver(Input::Scroll { x, y, dx, dy });
    }

    fn pinched(&mut self, [x, y]: [f32; 2], scale: f32, turn: f32) {
        self.deliver(Input::Pinch { x, y, scale, turn });
    }

    fn pinch_ended(&mut self) {
        self.deliver(Input::PinchEnd);
    }

    fn key_pressed(&mut self, press: KeyPress) {
        if let Some(input) = keys::input_of(press) {
            self.deliver(input);
        }
    }

    fn text_typed(&mut self, text: String, over: Option<[i32; 2]>) {
        let edited = over.and_then(|over| self.mirror.replaced(&text, over));
        self.deliver(match edited {
            Some(edit) => Input::Edit(edit),
            None => Input::Text(text),
        });
    }

    fn composition_changed(&mut self, text: String) {
        self.deliver(Input::Compose(text));
    }

    fn field_edited(&mut self, field: FieldText) {
        let edit = EditState::from_utf16(field.text, field.selection, field.composing);
        self.mirror.heard(&edit);
        self.deliver(Input::Edit(edit));
    }

    fn menu_closed(&mut self) {
        self.mirror.menu_closed();
        self.deliver(Input::MenuClosed);
    }

    fn editing_finished(&mut self, submitted: bool) {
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

    fn access_items(&mut self) -> Vec<AccessItem> {
        let mut read = self.session.access();
        read.retain(|access| access.scroll.is_none());
        read.into_iter()
            .map(|access| AccessItem {
                id: access.id,
                row: access.row,
                frame: access.frame,
                role: kind_of(&access),
                label: access.label,
                value: access.value,
                enabled: !access.state.off,
                selected: access.state.picked,
                checked: access.state.checked,
            })
            .collect()
    }

    fn access_adjusted(&mut self, id: u64, up: bool) {
        self.assist(id, AccessAction::Step(up));
    }

    fn go_back(&mut self) -> bool {
        let inside = self.back;
        if inside {
            self.deliver(Input::Back);
        }
        inside
    }

    fn access_activated(&mut self, id: u64) -> bool {
        self.assist(id, AccessAction::Activate);
        true
    }

    fn access_focused(&mut self, id: u64) {
        self.assist(id, AccessAction::Reveal);
    }

    fn access_scrolled(&mut self, at: usize, direction: isize) -> bool {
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

    fn state_changed(&mut self, standing: AppState) {
        self.deliver(Input::Life(match standing {
            AppState::Active => Life::Active,
            AppState::Inactive => Life::Inactive,
            AppState::Hidden => Life::Hidden,
        }));
        let hidden = standing == AppState::Hidden;
        match (std::mem::replace(&mut self.hidden, hidden), hidden) {
            (false, true) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.free_memory();
                }
            }
            (true, false) => self.schedule(),
            _ => {}
        }
    }

    fn memory_warning(&mut self) {
        self.deliver(Input::LowMemory);
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.session.save()
    }

    fn restore_state(&mut self, saved: &[u8]) {
        self.session.restore(saved);
    }

    fn link_opened(&mut self, link: &str) {
        self.session.open(link);
        self.schedule();
    }

    #[cfg(target_os = "macos")]
    fn closed(&mut self) {
        macos::keep(Ok(self.session.report()));
    }
}
