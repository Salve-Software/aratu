//! The shell of an Android activity.

mod painter;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use aratu_android::input::{
    Axis, InputEvent, KeyAction, KeyEvent, KeyMapChar, Keycode, MotionAction, MotionEvent, Source,
};
use aratu_android::{
    AndroidApp, Bridge, Choreographer, Edit, Event, Finger, InputStatus, Item, MainEvent, Opening,
    PollEvent, Touch, Way, Window,
};
use aratu_render::WindowRenderer;
use aratu_scene::{HitArea, Rgba};

use self::painter::{KeyboardSync, Painter};
use crate::mirror::{EditorMirror, EditorOverlay};
use crate::native::NativeViewChange;
use crate::numbers::AccessIds;
use crate::openings::{TouchRegion, inner_pixels, outer_pixels};
use crate::seats::ViewPlacement;
use crate::session::{FrameOutcome, Session};
use crate::slide::KeyboardAnimation;
use crate::stats::Report;
use crate::{
    Access, AccessAction, App, AppState, Appearance, BackPreview, Config, EditState, Error, Input,
    Insets, Key, Keyboard, Modifiers, Pointer, Role, TextInput, View, Waker,
};

const WHEEL_LINE: f32 = 40.0;
const IMMEDIATE_FRAME_AFTER: Duration = Duration::from_millis(40);
const MAX_KEYBOARD_STEP: u32 = 3;
const MAX_FRAMES_AHEAD: u32 = 3;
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
    let painter = Painter::start()?;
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
    if let Some(link) = bridge.as_ref().and_then(Bridge::link) {
        session.open_link(&link);
    }
    let bridge = bridge.map(Arc::new);
    if let Some(bridge) = bridge.clone() {
        painter.set_view_placer(move |seats| bridge.place_guests(&to_placements(seats)));
    }
    let mut runner = Runner {
        activity: activity.clone(),
        bridge,
        clock,
        session,
        window: None,
        painter,
        insets: None,
        last_view: None,
        draw_now: false,
        frame_started: None,
        keyboard: None,
        drawn_for: Instant::now(),
        refresh: Duration::ZERO,
        mirror: EditorMirror::default(),
        can_go_back: false,
        started: false,
        running: true,
        input_available: false,
        accent: None,
        wake_at: None,
        is_reader_on: false,
        access_ids: AccessIds::default(),
        touch_region: TouchRegion::default(),
        touched_view: None,
        failure: None,
        text_scale: 1.0,
    };
    runner.update_bar_icons();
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
        if std::mem::take(&mut runner.draw_now) {
            runner.draw_for_refresh(Instant::now());
        } else if let Some(refresh) = runner.clock.take_tick() {
            runner.draw_for_refresh(refresh);
        }
        runner.send_access_changes();
    }
    runner.close();
    match runner.failure {
        Some(error) => Err(error),
        None => Ok(runner.session.report()),
    }
}

fn to_placements(seats: &[(u32, ViewPlacement)]) -> Vec<aratu_android::Seat> {
    let seat = |(number, seat): &(u32, ViewPlacement)| aratu_android::Seat {
        number: *number,
        size: seat.size,
        part: seat.part,
        place: seat.place,
    };
    seats.iter().map(seat).collect()
}

fn access_items(read: &[Access], numbers: &[i32], scale: f32) -> Vec<Item> {
    let pixels = |points: f64| (points * f64::from(scale)).round() as i32;
    let item = |(access, number): (&Access, &i32)| {
        let [x, y, width, height] = access.frame.map(f64::from);
        let scroll = access.scroll.as_ref();
        let field = access.field.as_ref();
        let selection = field.and_then(|field| field.selection);
        let state = access.state;
        let marks = [
            scroll.is_some_and(|scroll| scroll.horizontal),
            selection.is_some(),
            field.is_some_and(|field| field.secure),
            field.is_some_and(|field| field.multiline),
            state.checked.is_some(),
            state.checked == Some(true),
            state.disabled,
            state.selected,
            state.adjustable,
        ];
        let marks = marks.map(i32::from);
        Item {
            number: *number,
            frame: [x, y, x + width, y + height].map(pixels),
            role: match access.role {
                Role::Text | Role::Guest(_) => 0,
                Role::Header => 1,
                Role::Button => 2,
                Role::Image => 3,
                Role::TextField => 4,
                Role::Scroll => 5,
            },
            marks: (marks.iter().enumerate()).fold(0, |all, (at, mark)| all | mark << at),
            inside: access.scroller.map_or(-1, |at| at as i32),
            scrolled: scroll.map_or([0, 0], |to| [to.scrolled, to.extent].map(pixels)),
            selected: selection.map_or([0, 0], |ends| ends.map(|at| at as i32)),
            listed: [
                scroll
                    .and_then(|scroll| scroll.rows)
                    .map_or(-1, |rows| rows as i32),
                access.index.map_or(-1, |at| at as i32),
            ],
            words: [access.label.clone(), access.value.clone()],
        }
    };
    read.iter().zip(numbers).map(item).collect()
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
    last_view: Option<View>,
    draw_now: bool,
    frame_started: Option<Instant>,
    keyboard: Option<KeyboardAnimation>,
    drawn_for: Instant,
    refresh: Duration,
    mirror: EditorMirror,
    can_go_back: bool,
    started: bool,
    running: bool,
    input_available: bool,
    accent: Option<char>,
    wake_at: Option<Instant>,
    is_reader_on: bool,
    access_ids: AccessIds,
    touch_region: TouchRegion,
    touched_view: Option<u32>,
    failure: Option<Error>,
    text_scale: f32,
}

impl<A: App> Runner<A> {
    fn poll_timeout(&self) -> Option<Duration> {
        if self.draw_now {
            return Some(Duration::ZERO);
        }
        let news_at = self
            .session
            .next_access_change()
            .filter(|_| self.has_screen_reader());
        let next = [self.wake_at, news_at].into_iter().flatten().min()?;
        Some(next.saturating_duration_since(Instant::now()) + Duration::from_millis(1))
    }

    fn has_screen_reader(&self) -> bool {
        self.is_reader_on && self.started
    }

    fn send_access_changes(&mut self) {
        let scale = self.scale();
        let Some(bridge) = self.bridge.as_ref().filter(|_| self.has_screen_reader()) else {
            return;
        };
        if let Some(read) = self.session.access_changes(Instant::now()) {
            let numbers = self.access_ids.assign(read);
            let items = access_items(read, &numbers, scale);
            bridge.show_items(&items, self.session.take_screen_change());
        }
    }

    fn perform_access_action(&mut self, number: i32, action: AccessAction) {
        let id = match self.access_ids.id(number) {
            Some(id) => id,
            None if matches!(action, AccessAction::SetFocusRing { .. }) => 0,
            None => return,
        };
        let Some(window) = &self.window else { return };
        let view = self.view(window);
        if self.session.perform_access_action(view, id, action) {
            self.request_frame();
        }
        self.apply_requests();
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

    fn system_appearance(&self) -> Appearance {
        match aratu_android::is_dark(&self.activity) {
            true => Appearance::Dark,
            false => Appearance::Light,
        }
    }

    fn update_bar_icons(&self) {
        let config = self.session.config();
        let background = config.background_in(config.appearance_in(self.system_appearance()));
        if let Some(bridge) = &self.bridge {
            bridge.set_dark_icons(is_light(background));
        }
    }

    fn view(&self, window: &Window) -> View {
        let size = window.size();
        let scale = self.scale();
        let [width, height] = size.map(|side| side as f32 / scale);
        let mut covered = self.insets_in(size.map(|side| side as i32));
        if let Some(slide) = &self.keyboard {
            covered[3] = slide.inset_at(self.drawn_for);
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
            appearance: self
                .session
                .config()
                .appearance_in(self.system_appearance()),
            text_scale: self.session.config().text_scale_in(self.text_scale),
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
                self.update_bar_icons();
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
                self.dispatch(Input::AppState(AppState::Inactive))
            }
            MainEvent::Resume { loader, .. } => {
                if !self.started
                    && let Some(saved) = loader.load()
                {
                    self.session.restore_state(&saved);
                }
                self.dispatch(Input::AppState(AppState::Active));
            }
            MainEvent::SaveState { saver, .. } if self.started => {
                aratu_android::keep_state(saver, &self.session.save_state());
            }
            MainEvent::Stop => self.dispatch(Input::AppState(AppState::Hidden)),
            MainEvent::LowMemory => self.dispatch(Input::LowMemory),
            MainEvent::Destroy => self.running = false,
            _ => {}
        }
    }

    fn open(&mut self) {
        let Some(window) = Window::of(&self.activity) else {
            return;
        };
        if let Some(bridge) = self.bridge.clone() {
            self.painter
                .on_first_frame(move || bridge.shown_first_frame());
        }
        self.painter.attach_window(window.clone());
        let view = self.view(&window);
        (self.window, self.last_view) = (Some(window), Some(view));
        if !std::mem::replace(&mut self.started, true) {
            self.session.start(view);
        }
        self.draw();
    }

    fn close(&mut self) {
        if let Some(slide) = self.keyboard.take_if(|slide| slide.is_driven)
            && let Some(bridge) = &self.bridge
        {
            bridge.move_keyboard(slide.to, 1.0, true);
        }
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

    fn request_frame(&mut self) {
        let rested = |begun: Instant| begun.elapsed() > IMMEDIATE_FRAME_AFTER;
        let still = self.window.is_some() && self.keyboard.is_none();
        self.draw_now = still && self.frame_started.is_none_or(rested);
        if !self.draw_now {
            self.clock.request();
        }
        if self.window.is_some() {
            self.painter.announce_frame();
        }
    }

    fn dispatch(&mut self, input: Input) {
        let view = self.window.as_ref().map(|window| self.view(window));
        let Some(view) = view.or(self.last_view) else {
            return;
        };
        self.last_view = Some(view);
        if self.session.input(view, input) {
            self.request_frame();
        }
        self.apply_requests();
    }

    fn draw(&mut self) {
        let Some(window) = &self.window else { return };
        self.frame_started = Some(Instant::now());
        let view = self.view(window);
        let mut views = Vec::new();
        let mut hear = |news| views.push(news);
        let step = self.session.frame(&mut self.painter, view, &mut hear);
        self.update_native_views(views);
        self.update_touch_region(matches!(step, FrameOutcome::Drawn { more: false }));
        if let Some(error) = self.painter.failure() {
            self.failure = Some(error);
            self.running = false;
        }
        match step {
            FrameOutcome::Drawn { more: true } | FrameOutcome::Retry => self.request_frame(),
            FrameOutcome::Drawn { more: false } | FrameOutcome::Skipped => {}
            FrameOutcome::Finished => {
                self.running = false;
                if let Some(bridge) = &self.bridge {
                    bridge.leave();
                }
            }
        }
        self.apply_requests();
    }

    fn update_native_views(&mut self, views: Vec<NativeViewChange>) {
        let Some(bridge) = &self.bridge else { return };
        for (number, view) in views {
            match view {
                Some(view) => bridge.bring_guest(number, self.painter.add_view(number), view),
                None => {
                    self.painter.remove_view(number);
                    bridge.leave_guest(number);
                }
            }
        }
    }

    fn update_touch_region(&mut self, still: bool) {
        let scale = self.scale();
        let reaches = self.session.guest_reaches();
        let (Some(told), Some(bridge)) = (self.touch_region.update(reaches, still), &self.bridge)
        else {
            return;
        };
        let opening = |(_, reach): &(u32, HitArea)| Opening {
            sides: inner_pixels(reach.rect, scale),
            excluded: reach
                .excluded
                .iter()
                .map(|over| outer_pixels(*over, scale))
                .collect(),
        };
        let openings: Vec<_> = told.iter().map(opening).collect();
        bridge.open_guests(&openings);
    }

    fn apply_requests(&mut self) {
        if let Some(at) = self.session.take_frame_at() {
            self.wake_at = Some(self.wake_at.map_or(at, |earlier| earlier.min(at)));
        }
        let back = self.session.take_back();
        let input = self.session.take_text_input();
        let aids = input.as_ref();
        let aids = aids.map(|input| self.mirror.changed_overlays(input.as_ref()).collect());
        let aids: Vec<EditorOverlay> = aids.unwrap_or_default();
        let keyboard = self.session.take_keyboard();
        let buzzes = self.session.take_long_press();
        let scale = self.scale();
        self.can_go_back = back.unwrap_or(self.can_go_back);
        let Some(bridge) = &self.bridge else { return };
        if let Some(inside) = back {
            bridge.set_goes_back(inside);
        }
        match input {
            Some(Some(input)) => {
                if let Some(input) = self.mirror.changed_input(&input) {
                    bridge.edit(&to_edit(input), input_type(input), !input.read_only);
                }
            }
            Some(None) => {
                self.mirror.close();
                bridge.stop_editing();
            }
            None => {}
        }
        for aid in aids {
            match aid {
                EditorOverlay::Menu(Some([x, y, width, height])) => {
                    let sides = [x, y, x + width, y + height];
                    bridge.show_menu(sides.map(|side| (side * scale).round() as i32));
                }
                EditorOverlay::Menu(None) => bridge.hide_menu(),
                EditorOverlay::Loupe(Some([x, y, width, height])) => {
                    let middle = [x + width / 2.0, y + height / 2.0];
                    bridge.show_loupe(middle.map(|side| side * scale));
                }
                EditorOverlay::Loupe(None) => bridge.hide_loupe(),
            }
        }
        if keyboard {
            bridge.show_keyboard();
        }
        if buzzes {
            bridge.buzz();
        }
    }

    fn draw_for_refresh(&mut self, refresh: Instant) {
        let Some(mut slide) = self.keyboard.take() else {
            self.drawn_for = refresh;
            self.painter.begin_refresh(refresh, KeyboardSync::None);
            return self.draw();
        };
        if self.painter.is_behind() {
            self.keyboard = Some(slide);
            return self.request_frame();
        }
        let with = match slide.is_driven {
            true => {
                let sets_off = self.drawn_for == slide.start;
                let most = self.refresh * if sets_off { 1 } else { MAX_KEYBOARD_STEP };
                let since = refresh.saturating_duration_since(self.drawn_for);
                slide.delay(since.saturating_sub(most));
                self.drawn_for = refresh;
                self.drive_keyboard(&slide)
            }
            false => {
                let whole =
                    self.painter.frame_latency().as_nanos() / self.refresh.as_nanos().max(1);
                let ahead = 1 + u32::try_from(whole)
                    .unwrap_or(MAX_FRAMES_AHEAD)
                    .min(MAX_FRAMES_AHEAD);
                self.drawn_for = refresh + self.refresh * ahead;
                KeyboardSync::Observed(self.drawn_for - self.refresh / 2)
            }
        };
        let over = slide.is_over(self.drawn_for);
        self.keyboard = Some(slide);
        self.painter.begin_refresh(refresh, with);
        self.draw();
        self.painter.flush_keyboard();
        match over {
            true => self.keyboard = None,
            false => self.request_frame(),
        }
    }

    fn drive_keyboard(&self, slide: &KeyboardAnimation) -> KeyboardSync {
        let Some(bridge) = self.bridge.clone() else {
            return KeyboardSync::None;
        };
        let when = self.drawn_for;
        let (covered, part, over) = (
            slide.height_at(when),
            slide.progress(when),
            slide.is_over(when),
        );
        KeyboardSync::Driven {
            refresh: self.refresh,
            moves: Box::new(move || bridge.move_keyboard(covered, part, over)),
        }
    }

    fn start_keyboard_animation(&mut self, way: Way) {
        let led = way.began.is_none();
        let from = match &self.keyboard {
            Some(slide) if slide.is_driven && led => slide.height_at(self.drawn_for),
            _ => way.from,
        };
        let to = way.to.unwrap_or(from);
        if led {
            self.drawn_for = Instant::now();
        }
        self.refresh = way.refresh;
        self.insets = self.insets.map(|[left, top, right, _]| {
            let covered = to.max(way.least);
            [left, top, right, covered]
        });
        self.keyboard = Some(KeyboardAnimation {
            from,
            to,
            min_inset: way.least,
            start: way.began.unwrap_or(self.drawn_for),
            duration: way.lasts,
            curve: way.curve,
            is_driven: led,
        });
        self.request_frame();
    }

    fn go_back(&mut self) {
        match (&self.bridge, self.can_go_back) {
            (Some(bridge), false) => bridge.leave(),
            _ => self.dispatch(Input::Back),
        }
    }

    fn take_java_events(&mut self) {
        let events = match &self.bridge {
            Some(bridge) => bridge.take_events(),
            None => return,
        };
        for event in events {
            let input = match event {
                Event::Edges(edges) => {
                    (self.insets, self.keyboard) = (Some(edges), None);
                    Input::Resize
                }
                Event::Slides(way) => {
                    self.start_keyboard_animation(way);
                    continue;
                }
                Event::Edited(edit) => {
                    let state = EditState::from_utf16(edit.text, edit.selection, edit.composing);
                    self.mirror.heard(&state);
                    Input::Edit(state)
                }
                Event::Submitted => Input::Key {
                    key: Key::Enter,
                    modifiers: Modifiers {
                        command: true,
                        ..Modifiers::default()
                    },
                },
                Event::Back => Input::Back,
                Event::BackStarted => Input::BackPreview(BackPreview::Began),
                Event::BackMoved(progress) => Input::BackPreview(BackPreview::Moved(progress)),
                Event::BackCancelled => Input::BackPreview(BackPreview::Cancelled),
                Event::ShortOfMemory => Input::LowMemory,
                Event::MenuClosed => {
                    self.mirror.menu_closed();
                    Input::MenuClosed
                }
                Event::Reading(on) => {
                    self.is_reader_on = on;
                    self.access_ids = AccessIds::default();
                    self.session.resend_access();
                    continue;
                }
                Event::Asked(number, action, text) => {
                    let action = match action {
                        0 => AccessAction::Activate,
                        1 => AccessAction::ScrollBackward,
                        2 => AccessAction::ScrollForward,
                        3 => AccessAction::Reveal,
                        5 => AccessAction::Adjust(true),
                        6 => AccessAction::Adjust(false),
                        _ => AccessAction::SetText(text),
                    };
                    self.perform_access_action(number, action);
                    continue;
                }
                Event::Opened(link) => {
                    self.session.open_link(&link);
                    self.request_frame();
                    continue;
                }
                Event::GuestDrew(serial) => {
                    self.painter.view_drawn(serial);
                    continue;
                }
                Event::Marked(number, color, width) => {
                    let [alpha, red, green, blue] = color.to_be_bytes();
                    let color = Rgba([red, green, blue, alpha]);
                    let width = width as f32 / self.scale();
                    self.perform_access_action(number, AccessAction::SetFocusRing { color, width });
                    continue;
                }
            };
            self.dispatch(input);
        }
    }

    fn take_input(&mut self) {
        if !std::mem::take(&mut self.input_available) {
            return;
        }
        let activity = self.activity.clone();
        let Ok(mut events) = activity.input_events_iter() else {
            return;
        };
        while events.next(|event| match event {
            InputEvent::MotionEvent(motion) => self.handle_motion(motion),
            InputEvent::KeyEvent(key) => self.handle_key(key),
            _ => InputStatus::Unhandled,
        }) {}
    }

    fn touch_native_view(&mut self, event: &MotionEvent) -> bool {
        let action = event.action();
        if action == MotionAction::Down {
            let (scale, finger) = (self.scale(), event.pointer_at_index(0));
            let at = [finger.x() / scale, finger.y() / scale];
            self.touched_view = self.session.guest_at(at).map(|(number, _)| number);
        }
        let (Some(number), Some(bridge)) = (self.touched_view, &self.bridge) else {
            return false;
        };
        let fingers = event.pointers().map(|finger| Finger {
            id: finger.pointer_id(),
            at: [finger.x(), finger.y()],
            pressure: finger.pressure(),
            size: finger.size(),
        });
        let index = match action {
            MotionAction::PointerDown | MotionAction::PointerUp => event.pointer_index() << 8,
            _ => 0,
        };
        let touch = Touch {
            began: event.down_time(),
            now: event.event_time(),
            action: u32::from(action) as i32 | index as i32,
            fingers: fingers.collect(),
            device: event.device_id(),
            source: u32::from(event.source()) as i32,
        };
        bridge.touch_guest(number, &touch);
        if matches!(action, MotionAction::Up | MotionAction::Cancel) {
            self.touched_view = None;
        }
        true
    }

    fn handle_motion(&mut self, event: &MotionEvent) -> InputStatus {
        if self.touch_native_view(event) {
            return InputStatus::Handled;
        }
        let scale = self.scale();
        let mouse = matches!(event.source(), Source::Mouse);
        let at = |index: usize| {
            let pointer = event.pointer_at_index(index);
            let which = match mouse {
                true => Pointer::Mouse,
                false => Pointer::Touch(pointer.pointer_id().unsigned_abs()),
            };
            (pointer.x() / scale, pointer.y() / scale, which)
        };
        let input = match event.action() {
            MotionAction::Down | MotionAction::PointerDown => {
                let (x, y, pointer) = at(event.pointer_index());
                Input::Down { x, y, pointer }
            }
            MotionAction::Move => {
                for index in 0..event.pointer_count() {
                    let (x, y, pointer) = at(index);
                    self.dispatch(Input::Move { x, y, pointer });
                }
                return InputStatus::Handled;
            }
            MotionAction::Up | MotionAction::PointerUp => {
                let (x, y, pointer) = at(event.pointer_index());
                Input::Up { x, y, pointer }
            }
            MotionAction::Cancel => Input::Cancel,
            MotionAction::Scroll => {
                let (x, y, _) = at(0);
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

    fn handle_key(&mut self, event: &KeyEvent) -> InputStatus {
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
            None => self.typed_character(event),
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
                let typed = self.combine_accent(event.device_id(), typed);
                self.handle_character(typed, modifiers);
            }
            (None, Some(KeyMapChar::CombiningAccent(accent))) => self.accent = Some(accent),
            _ => self.go_back(),
        }
        InputStatus::Handled
    }

    fn typed_character(&self, event: &KeyEvent) -> Option<KeyMapChar> {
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

    fn combine_accent(&mut self, device: i32, letter: char) -> char {
        let accent = self.accent.take();
        let keys = self.activity.device_key_character_map(device).ok();
        accent
            .zip(keys)
            .and_then(|(accent, keys)| keys.get_dead_char(accent, letter).ok().flatten())
            .unwrap_or(letter)
    }

    fn handle_character(&mut self, typed: char, modifiers: Modifiers) {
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

fn to_edit(input: &TextInput) -> Edit {
    Edit {
        text: input.state.text.clone(),
        selection: input.state.selection_in_utf16(),
        composing: None,
    }
}

fn input_type(input: &TextInput) -> i32 {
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
    const CLASS: i32 = 0xf;
    const MULTI_LINE: i32 = 0x2_0000;
    let kind = match (input.keyboard, input.secure) {
        (Keyboard::Number, true) => NUMBER | NUMERIC_PASSWORD,
        (_, true) => TEXT | PASSWORD,
        (Keyboard::Text, false) => TEXT | CAPITALIZE_SENTENCES | CORRECT,
        (Keyboard::Number, false) => NUMBER,
        (Keyboard::Decimal, false) => NUMBER | DECIMAL,
        (Keyboard::Phone, false) => PHONE,
        (Keyboard::Email, false) => TEXT | EMAIL,
        (Keyboard::Url, false) => TEXT | URI,
    };
    match input.multiline && kind & CLASS == TEXT {
        true => kind | MULTI_LINE,
        false => kind,
    }
}
