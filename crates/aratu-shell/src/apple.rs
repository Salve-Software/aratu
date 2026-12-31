//! The shell of iOS and macOS.

#[cfg(all(target_os = "ios", feature = "hosted"))]
pub(crate) mod hosted;
#[cfg(target_os = "ios")]
pub(crate) mod ios;
mod keys;
#[cfg(target_os = "macos")]
mod macos;

use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_metal::host::turns::AppId;
use aratu_metal::host::{
    self, AccessItem, AccessRole, FieldAccess, FieldText, Geometry, Host, KeyPress, ScrollRange,
    Touch, TouchPhase,
};
use aratu_metal::{
    AdaptiveBackend, FrameClock, LayerBackend, MountedView, SceneView, SurfaceBackend,
    WindowBackend,
};
use aratu_render::WindowRenderer;
use raw_window_handle::RawWindowHandle;

use crate::editor_mirror::EditorMirror;
use crate::session::{FrameOutcome, Session};
use crate::stats::Report;
use crate::tab_bars::{Told, sides_around, with_tab_bars};
use crate::{
    Access, AccessAction, App, AppState, Appearance, Backend, Config, EditState, Error, Input,
    Insets, Key, Modifiers, Pointer, Preferences, Role, TextInput, View, Waker, scroller_around,
};

const IDLE_AFTER: Duration = Duration::from_secs(1);

#[cfg(target_os = "macos")]
use aratu_metal::appkit as platform;
#[cfg(target_os = "ios")]
use aratu_metal::uikit as platform;
#[cfg(target_os = "ios")]
use ios as system;
#[cfg(target_os = "macos")]
use macos as system;

pub(crate) type PassInput = fn(&mut EditorMirror, Option<TextInput>);

pub(crate) const PASS_INPUT: PassInput = system::set_text_input;

pub(crate) fn run(config: Config, app: impl App + 'static) -> Result<Report, Error> {
    system::run(config, app)
}

fn is_keyboard_moving() -> bool {
    #[cfg(target_os = "ios")]
    return platform::is_keyboard_moving();
    #[cfg(not(target_os = "ios"))]
    false
}

struct State<A> {
    session: Session<A>,
    renderer: Option<Box<dyn WindowRenderer>>,
    scene_view: Option<Rc<SceneView>>,
    clock: Option<FrameClock>,
    view: View,
    mirror: EditorMirror,
    can_go_back: bool,
    hidden: bool,
    drawn_at: Option<Instant>,
    owed_at: Option<Instant>,
    wake_at: Option<Instant>,
    announce_at: Option<Instant>,
    idle_at: Option<Instant>,
    #[cfg(target_os = "ios")]
    drawing: ios::DrawingFingers,
}

fn waker_of(app: AppId) -> Waker {
    Waker::new(move || host::wake(app))
}

fn schedule_timer(scheduled: &mut Option<Instant>, at: Instant) {
    if scheduled.is_none_or(|earlier| at < earlier) {
        *scheduled = Some(at);
        host::start_timer(at.saturating_duration_since(Instant::now()));
    }
}

impl<A: App> State<A> {
    fn new(config: Config, app: A, waker: Waker) -> Self {
        Self {
            session: Session::new(config, app, waker),
            renderer: None,
            scene_view: None,
            clock: None,
            view: View {
                width: 0.0,
                height: 0.0,
                scale: 1.0,
                safe_area: Insets::default(),
                bottom_bar: 0.0,
                appearance: Appearance::Light,
                text_scale: 1.0,
                drawn_ahead: [0.0, 0.0],
            },
            mirror: EditorMirror::default(),
            can_go_back: false,
            hidden: false,
            drawn_at: None,
            owed_at: None,
            wake_at: None,
            announce_at: None,
            idle_at: None,
            #[cfg(target_os = "ios")]
            drawing: ios::DrawingFingers::default(),
        }
    }

    // The clock of a phone goes on under what another app shows over this one.
    fn is_covered(&self) -> bool {
        cfg!(all(target_os = "ios", feature = "hosted")) && self.hidden
    }

    fn request_frame(&mut self) {
        if self.is_covered() {
            return;
        }
        let Some(clock) = &self.clock else {
            return schedule_timer(&mut self.owed_at, Instant::now());
        };
        let last = self.drawn_at;
        match last.map_or(Some(Duration::ZERO), |drawn| clock.delay_after(drawn)) {
            None => clock.set_running(true),
            Some(Duration::ZERO) => self.draw_frame(),
            Some(wait) => schedule_timer(&mut self.owed_at, Instant::now() + wait),
        }
    }

    fn keep_clock_running(&mut self) {
        if self.is_covered() {
            return;
        }
        let wait = match &self.clock {
            Some(clock) => {
                clock.set_running(true);
                clock.delay_after(Instant::now())
            }
            None => Some(Duration::ZERO),
        };
        if let Some(wait) = wait {
            schedule_timer(&mut self.owed_at, Instant::now() + wait);
        }
    }

    fn stop_clock(&mut self) {
        if let Some(clock) = &self.clock {
            clock.set_running(false);
        }
        schedule_timer(&mut self.idle_at, Instant::now() + IDLE_AFTER);
    }

    fn enter_idle(&mut self) {
        if self.hidden {
            return;
        }
        let calm = self.drawn_at.map(|drawn| drawn + IDLE_AFTER);
        if let Some(calm) = calm.filter(|calm| *calm > Instant::now()) {
            return schedule_timer(&mut self.idle_at, calm);
        }
        if self
            .renderer
            .as_mut()
            .is_some_and(|renderer| renderer.enter_idle())
        {
            self.draw_frame();
        }
    }

    fn apply_requests(&mut self) {
        if let Some(at) = self.session.take_frame_at() {
            schedule_timer(&mut self.wake_at, at);
        }
        system::pass_fields(&mut self.session, &mut self.mirror);
        #[cfg(target_os = "ios")]
        if let Some(is_shown) = self.session.take_shows_keyboard() {
            system::set_keyboard_shown(is_shown);
        }
        if let Some(inside) = self.session.take_back() {
            self.can_go_back = inside;
        }
        self.announce_changes();
    }

    fn announce_changes(&mut self) {
        let Some(at) = self.session.next_access_change() else {
            return;
        };
        platform::access_changed();
        if !platform::is_screen_reader_on() {
            return;
        }
        let now = Instant::now();
        if self.session.access_changes(now).is_some() {
            if self.session.take_screen_change() {
                platform::announce_screen();
            } else {
                platform::announce_changes();
            }
        } else if at > now {
            schedule_timer(&mut self.announce_at, at);
        }
    }

    fn perform_access_action(&mut self, id: u64, action: AccessAction) {
        let view = self.view;
        if self.session.perform_access_action(view, id, action) {
            self.request_frame();
        }
        self.apply_requests();
    }

    fn deliver(&mut self, input: Input) {
        self.deliver_at(input, Instant::now());
    }

    fn deliver_at(&mut self, input: Input, time: Instant) {
        let view = self.view;
        if self.session.input(view, input, time) {
            self.request_frame();
        }
        self.apply_requests();
    }

    fn draw_frame(&mut self) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        #[cfg(target_os = "ios")]
        if self.drawing.are_any() {
            self.session
                .set_seen_at(aratu_metal::uikit::next_presentation());
        }
        let stage = self.scene_view.as_ref();
        let step = (self.session).frame(renderer.as_mut(), self.view, &mut |(number, view)| {
            if let Some(stage) = stage {
                stage.set_native_view(number, view);
            }
        });
        (self.drawn_at, self.owed_at) = (Some(Instant::now()), None);
        self.apply_requests();
        match step {
            FrameOutcome::Drawn { more: true } | FrameOutcome::Retry => self.keep_clock_running(),
            FrameOutcome::Drawn { .. } | FrameOutcome::Skipped if is_keyboard_moving() => {
                self.keep_clock_running();
            }
            FrameOutcome::Drawn { more: false } | FrameOutcome::Skipped => self.stop_clock(),
            FrameOutcome::Finished => system::finish(Ok(self.session.report())),
        }
    }
}

type RendererAndView = (Box<dyn WindowRenderer>, Option<Rc<SceneView>>);

fn create_renderer(
    backend: Backend,
    view: RawWindowHandle,
    width: u32,
    height: u32,
) -> Result<RendererAndView, Error> {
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
        Backend::Vulkan => return Err(Error::VulkanUnavailable),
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
        bottom_bar: geometry.bottom_bar,
        appearance: config.appearance_in(if geometry.dark {
            Appearance::Dark
        } else {
            Appearance::Light
        }),
        text_scale: config.text_scale_in(geometry.text_scale),
        drawn_ahead: [0.0, 0.0],
    }
}

fn preferences_of(asked: host::Preferences) -> Preferences {
    Preferences {
        reduced_motion: asked.reduced_motion,
        added_weight: if asked.bold_text {
            Preferences::BOLD_TEXT
        } else {
            0
        },
        more_contrast: asked.more_contrast,
        reduced_transparency: asked.reduced_transparency,
    }
}

fn scroll_direction(direction: isize) -> (Option<bool>, bool) {
    match direction {
        1 => (Some(true), false),
        2 => (Some(true), true),
        3 => (Some(false), false),
        4 => (Some(false), true),
        5 => (None, true),
        _ => (None, false),
    }
}

fn to_item(access: &Access, inside: Option<usize>) -> AccessItem {
    let value = if access.value.is_empty() {
        &access.hint
    } else {
        &access.value
    };
    AccessItem {
        id: access.id,
        row: access.row,
        inside,
        frame: access.frame,
        role: to_role(access),
        label: access.label.clone(),
        value: value.clone(),
        enabled: !access.state.disabled,
        selected: access.state.selected,
        checked: access.state.checked,
        actions: access.actions.clone(),
    }
}

fn to_bar(tabs: &[Access], inside: Option<usize>) -> AccessItem {
    let [left, top, right, bottom] = sides_around(tabs);
    AccessItem {
        id: tabs.first().map_or(0, |tab| tab.id),
        row: 0,
        inside,
        frame: [left, top, right - left, bottom - top],
        role: AccessRole::TabBar,
        label: String::new(),
        value: String::new(),
        enabled: true,
        selected: false,
        checked: None,
        actions: Vec::new(),
    }
}

fn to_role(access: &Access) -> AccessRole {
    if let Some(scroll) = access.scroll {
        return AccessRole::Scroll(ScrollRange {
            horizontal: scroll.horizontal,
            is_mirrored: scroll.is_mirrored,
            scrolled: scroll.scrolled,
            extent: scroll.extent,
            is_list: scroll.rows.is_some(),
        });
    }
    if let Some(field) = access.field {
        return AccessRole::Field(FieldAccess {
            is_multiline: field.multiline,
            is_secure: field.secure,
            is_edited: field.selection.is_some(),
        });
    }
    match access.role {
        _ if access.state.adjustable => AccessRole::Slider,
        _ if access.state.checked.is_some() => AccessRole::Toggle,
        Role::Button => AccessRole::Button,
        Role::Link => AccessRole::Link,
        Role::Tab => AccessRole::Tab,
        Role::Header => AccessRole::Header,
        Role::Image => AccessRole::Image,
        Role::Text | Role::TextField | Role::Scroll => AccessRole::Text,
        Role::NativeView(number) => AccessRole::NativeView(number),
    }
}

impl<A: App> Host for State<A> {
    fn forced_dark(&self) -> Option<bool> {
        let forced = self.session.config().forced_appearance();
        forced.map(|forced| forced == Appearance::Dark)
    }

    fn attached(&mut self, view: RawWindowHandle, geometry: Geometry) {
        self.clock = FrameClock::new(view, platform::refresh);
        let backend = match self.session.config().backend {
            Backend::Wgpu => Backend::Wgpu,
            _ if self.clock.is_none() => Backend::Metal,
            chosen => chosen,
        };
        match create_renderer(backend, view, geometry.width, geometry.height) {
            Ok((renderer, stage)) => (self.renderer, self.scene_view) = (Some(renderer), stage),
            Err(error) => return system::finish(Err(error)),
        }
        self.view = view_of(geometry, self.session.config());
        let view = self.view;
        (self.session).set_preferences(preferences_of(geometry.preferences));
        self.session.start(view);
        self.draw_frame();
    }

    fn resized(&mut self, geometry: Geometry) {
        self.view = view_of(geometry, self.session.config());
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.resize(geometry.width, geometry.height);
        }
        let view = self.view;
        (self.session).set_preferences(preferences_of(geometry.preferences));
        self.session.input(view, Input::Resize, Instant::now());
        self.draw_frame();
    }

    fn vsync(&mut self) {
        self.draw_frame();
    }

    fn woken(&mut self) {
        self.deliver(Input::Woken);
    }

    fn timer_fired(&mut self) {
        let now = Instant::now();
        let came = |at: &mut Option<Instant>| at.take_if(|at| *at <= now).is_some();
        if came(&mut self.announce_at) {
            self.announce_changes();
        }
        let (owed, woken) = (came(&mut self.owed_at), came(&mut self.wake_at));
        if came(&mut self.idle_at) {
            self.enter_idle();
        }
        match owed && self.clock.is_none() {
            true => self.draw_frame(),
            false if woken && self.hidden => self.deliver(Input::Woken),
            false if owed || woken => self.request_frame(),
            false => {}
        }
    }

    fn animates_with_keyboard(&self) -> bool {
        let renderer = self.renderer.as_ref();
        renderer.is_some_and(|renderer| renderer.follows_animations())
    }

    fn touch(&mut self, touch: Touch) {
        let [x, y] = touch.at;
        let pointer = touch.finger.map_or(Pointer::Mouse, Pointer::Touch);
        let input = match touch.phase {
            TouchPhase::Began => Input::Down { x, y, pointer },
            TouchPhase::Moved => Input::Move { x, y, pointer },
            TouchPhase::Ended => Input::Up { x, y, pointer },
            TouchPhase::Cancelled => Input::Cancel,
        };
        self.deliver_at(input, touch.time);
        #[cfg(target_os = "ios")]
        self.update_followed(pointer, touch.phase);
    }

    #[cfg(target_os = "ios")]
    fn follows_closely(&self, finger: u32) -> bool {
        self.drawing.has(Pointer::Touch(finger))
    }

    #[cfg(target_os = "ios")]
    fn traced(&mut self, finger: u32, points: &[([f32; 2], Instant)]) {
        self.trace(Pointer::Touch(finger), points);
    }

    fn native_view_at(&mut self, at: [f32; 2]) -> Option<(MountedView, [f32; 2])> {
        let (number, at) = self.session.native_view_at(at)?;
        Some((self.native_view(number)?, at))
    }

    #[cfg(target_os = "ios")]
    fn glass_at(&mut self, at: [f32; 2]) -> Option<(MountedView, [f32; 2])> {
        let (number, at) = self.session.glass_at(at)?;
        Some((self.native_view(number)?, at))
    }

    #[cfg(target_os = "ios")]
    fn can_drag_around(&mut self, at: [f32; 2], travel: [f32; 2]) -> bool {
        let view = self.session.native_view_at(at);
        view.is_some_and(|(view, _)| self.session.can_drag_around(view, travel))
    }

    #[cfg(target_os = "ios")]
    fn keyboard_reach(&mut self, finger: u32, to: [f32; 2]) -> Option<f32> {
        self.session.keyboard_reach(Pointer::Touch(finger), to)
    }

    fn native_view(&mut self, number: u32) -> Option<MountedView> {
        self.scene_view.as_ref()?.native_view(number)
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
        if let Some(input) = keys::to_input(press) {
            self.deliver(input);
        }
    }

    fn text_typed(&mut self, text: String, over: Option<[i32; 2]>) {
        let edited = over.and_then(|over| self.mirror.with_replacement(&text, over));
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

    fn field_filled(&mut self, field: u32, text: String) {
        self.deliver(Input::Fill { field, text });
    }

    fn field_focused(&mut self, number: u32) {
        self.deliver(Input::FocusField(number));
    }

    fn menu_closed(&mut self) {
        self.mirror.menu_closed();
        self.deliver(Input::MenuClosed);
    }

    fn focus_lost(&mut self) {
        self.deliver(Input::FocusLost);
    }

    #[cfg(target_os = "ios")]
    fn keyboard_moves(&mut self) {
        let written_in = self
            .scene_view
            .as_ref()
            .and_then(|view| view.native_field());
        if let Some((view, frame)) = written_in {
            self.deliver(Input::NativeField { view, frame });
        }
    }

    fn editing_finished(&mut self, submitted: bool) {
        let key = if submitted { Key::Enter } else { Key::Escape };
        let modifiers = Modifiers {
            command: submitted,
            ..Modifiers::default()
        };
        self.deliver(Input::Key { key, modifiers });
    }

    fn access_items(&mut self) -> Vec<AccessItem> {
        let read = self.session.access();
        let told = with_tab_bars(&read).into_iter();
        let items = told.map(|(told, inside)| match told {
            Told::Element(access) => to_item(access, inside),
            Told::TabBar(tabs) => to_bar(tabs, inside),
        });
        items.collect()
    }

    fn access_adjusted(&mut self, id: u64, up: bool) {
        self.perform_access_action(id, AccessAction::Adjust(up));
    }

    fn access_performed(&mut self, id: u64, action: usize) {
        self.perform_access_action(id, AccessAction::Perform(action));
    }

    fn status_bar_tapped(&mut self) {
        self.deliver(Input::StatusBar);
    }

    fn go_back(&mut self) -> bool {
        let inside = self.can_go_back;
        if inside {
            self.deliver(Input::Back);
        }
        inside
    }

    fn access_activated(&mut self, id: u64) -> bool {
        self.perform_access_action(id, AccessAction::Activate);
        true
    }

    fn access_focused(&mut self, id: u64) {
        self.perform_access_action(id, AccessAction::Reveal);
    }

    fn access_scrolled(&mut self, id: u64, direction: isize) -> bool {
        let (across, on) = scroll_direction(direction);
        let read = self.session.access();
        let scroll = scroller_around(&read, id, across, on);
        let Some((id, scroll)) = scroll.and_then(|found| Some((found.id, found.scroll?))) else {
            return false;
        };
        self.perform_access_action(
            id,
            if scroll.goes_forward(across, on) {
                AccessAction::ScrollForward
            } else {
                AccessAction::ScrollBackward
            },
        );
        true
    }

    fn access_scrolled_to(&mut self, id: u64, place: f64) {
        self.perform_access_action(id, AccessAction::ScrollTo(place));
    }

    fn state_changed(&mut self, state: host::AppState) {
        self.deliver(Input::AppState(match state {
            host::AppState::Active => AppState::Active,
            host::AppState::Inactive => AppState::Inactive,
            host::AppState::Hidden => AppState::Hidden,
        }));
        let hidden = state == host::AppState::Hidden;
        match (std::mem::replace(&mut self.hidden, hidden), hidden) {
            (false, true) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.free_memory();
                }
                if self.is_covered() {
                    self.stop_clock();
                }
            }
            (true, false) => self.request_frame(),
            _ => {}
        }
    }

    fn memory_warning(&mut self) {
        self.deliver(Input::LowMemory);
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.session.save_state()
    }

    fn restore_state(&mut self, saved: &[u8]) {
        self.session.restore_state(saved);
    }

    fn link_opened(&mut self, link: &str) {
        self.session.open_link(link);
        self.request_frame();
    }

    #[cfg(target_os = "macos")]
    fn closed(&mut self) {
        macos::set_outcome(Ok(self.session.report()));
    }

    #[cfg(all(target_os = "ios", feature = "hosted"))]
    fn closed(&mut self) {
        self.session.end();
    }

    #[cfg(all(target_os = "ios", feature = "hosted"))]
    fn set_current(&mut self, is_current: bool) {
        self.session.set_current(is_current);
    }

    #[cfg(all(target_os = "ios", feature = "hosted"))]
    fn takes_drag(&mut self, at: [f32; 2], travel: [f32; 2]) -> bool {
        self.session.takes_drag(at, travel)
    }
}
