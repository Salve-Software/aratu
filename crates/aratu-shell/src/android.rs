//! The shell in an Android activity: its window, a frame per vsync, touches, keys and text.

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

use self::painter::{Painter, With};
use crate::mirror::{Aid, Mirror};
use crate::native::News;
use crate::numbers::Numbers;
use crate::openings::{Openings, around, inside};
use crate::seats::Seat;
use crate::session::{Session, Step};
use crate::slide::Slide;
use crate::stats::Report;
use crate::{
    Access, AccessAction, App, Appearance, BackPreview, Config, EditState, Error, Input, Insets,
    Key, Keyboard, Life, Modifiers, Pointer, Role, TextInput, View, Waker,
};

const WHEEL_LINE: f32 = 40.0;
/// How long after a frame the next begins as it is asked for, and not with a refresh.
const REST: Duration = Duration::from_millis(40);
/// How many refreshes a keyboard the app leads goes on by at most, for a frame that took longer.
const STRIDE: u32 = 3;
/// How many refreshes more than the next a frame is drawn ahead of a keyboard the system moves.
const AHEAD: u32 = 3;
/// Pixels per point at the density the system calls medium.
const MEDIUM_DPI: f32 = 160.0;

aratu_android::on_launch!(Painter::get_ready);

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
    let (looper, cue) = (activity.create_waker(), painter.cue());
    let show = move |refresh| cue.give(refresh);
    let bridge = Bridge::connect(&activity, move || looper.wake(), show);
    if let Some(link) = bridge.as_ref().and_then(Bridge::link) {
        session.open(&link);
    }
    let bridge = bridge.map(Arc::new);
    if let Some(bridge) = bridge.clone() {
        painter.place_guests_by(move |seats| bridge.place_guests(&seats_for(seats)));
    }
    let mut runner = Runner {
        activity: activity.clone(),
        bridge,
        clock,
        session,
        window: None,
        painter,
        edges: None,
        seen: None,
        at_once: false,
        begun_at: None,
        slide: None,
        drawn_for: Instant::now(),
        refresh: Duration::ZERO,
        mirror: Mirror::default(),
        back: false,
        started: false,
        running: true,
        has_input: false,
        accent: None,
        wake_at: None,
        reading: false,
        numbers: Numbers::default(),
        openings: Openings::default(),
        touched: None,
        failure: None,
        text_scale: 1.0,
    };
    runner.tint_bars();
    runner.text_scale = runner
        .bridge
        .as_ref()
        .map_or(1.0, |bridge| bridge.font_scale());
    while runner.running {
        activity.poll_events(runner.patience(), |event| {
            if let PollEvent::Main(event) = event {
                runner.follow(&event);
            }
        });
        runner.take_input();
        runner.hear();
        if woken.swap(false, Ordering::Acquire) {
            runner.dispatch(Input::Woken);
        }
        if runner.is_due() {
            runner.go_on();
        }
        if std::mem::take(&mut runner.at_once) {
            runner.tick(Instant::now());
        } else if let Some(refresh) = runner.clock.take_tick() {
            runner.tick(refresh);
        }
        runner.read_out();
    }
    runner.close();
    match runner.failure {
        Some(error) => Err(error),
        None => Ok(runner.session.report()),
    }
}

/// Where guests go as the activity takes it.
fn seats_for(seats: &[(u32, Seat)]) -> Vec<aratu_android::Seat> {
    let seat = |(number, seat): &(u32, Seat)| aratu_android::Seat {
        number: *number,
        size: seat.size,
        part: seat.part,
        place: seat.place,
    };
    seats.iter().map(seat).collect()
}

/// What is read as the activity takes it, each under its number.
fn items(read: &[Access], numbers: &[i32], scale: f32) -> Vec<Item> {
    let pixels = |points: f64| (points * f64::from(scale)).round() as i32;
    let item = |(access, number): (&Access, &i32)| {
        let [x, y, width, height] = access.frame.map(f64::from);
        let scroll = access.scroll.as_ref();
        let field = access.field.as_ref();
        let selection = field.and_then(|field| field.selection);
        let state = access.state;
        let marks = [
            scroll.is_some_and(|scroll| scroll.across),
            selection.is_some(),
            field.is_some_and(|field| field.secure),
            field.is_some_and(|field| field.multiline),
            state.checked.is_some(),
            state.checked == Some(true),
            state.off,
            state.picked,
            state.steps,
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
            inside: access.inside.map_or(-1, |at| at as i32),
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
    edges: Option<[i32; 4]>,
    seen: Option<View>,
    at_once: bool,
    begun_at: Option<Instant>,
    slide: Option<Slide>,
    drawn_for: Instant,
    refresh: Duration,
    mirror: Mirror,
    back: bool,
    started: bool,
    running: bool,
    has_input: bool,
    accent: Option<char>,
    wake_at: Option<Instant>,
    reading: bool,
    numbers: Numbers,
    openings: Openings,
    touched: Option<u32>,
    failure: Option<Error>,
    text_scale: f32,
}

impl<A: App> Runner<A> {
    /// How long to wait for something to happen; for ever, when nothing is due.
    fn patience(&self) -> Option<Duration> {
        if self.at_once {
            return Some(Duration::ZERO);
        }
        let news_at = self.session.news_at().filter(|_| self.tells());
        let next = [self.wake_at, news_at].into_iter().flatten().min()?;
        Some(next.saturating_duration_since(Instant::now()) + Duration::from_millis(1))
    }

    /// Whether a service reads the screen and the app began, so that there is something to tell.
    fn tells(&self) -> bool {
        self.reading && self.started
    }

    /// Tells the services that read the screen what is on it, when that changed.
    fn read_out(&mut self) {
        let scale = self.scale();
        let Some(bridge) = self.bridge.as_ref().filter(|_| self.tells()) else {
            return;
        };
        if let Some(read) = self.session.news(Instant::now()) {
            let numbers = self.numbers.follow(read);
            let items = items(read, &numbers, scale);
            bridge.show_items(&items, self.session.take_screen());
        }
    }

    /// Does for a service what it asks of what goes by a number.
    fn assist(&mut self, number: i32, action: AccessAction) {
        let id = match self.numbers.id(number) {
            Some(id) => id,
            None if matches!(action, AccessAction::Mark { .. }) => 0,
            None => return,
        };
        let Some(window) = &self.window else { return };
        let view = self.view(window);
        if self.session.assist(view, id, action) {
            self.ask_for_frame();
        }
        self.settle();
    }

    fn is_due(&mut self) -> bool {
        self.wake_at.take_if(|at| *at <= Instant::now()).is_some()
    }

    /// Has the app do what was due by now: in a frame, or without one while nothing shows it.
    fn go_on(&mut self) {
        match self.window {
            Some(_) => self.ask_for_frame(),
            None => self.dispatch(Input::Woken),
        }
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

    /// Whether the system shows things light or dark now.
    fn system_appearance(&self) -> Appearance {
        match aratu_android::is_dark(&self.activity) {
            true => Appearance::Dark,
            false => Appearance::Light,
        }
    }

    /// Has the icons of the system bars stand out from the window's color in the app's appearance.
    fn tint_bars(&self) {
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
        let mut covered = self.covered(size.map(|side| side as i32));
        if let Some(slide) = &self.slide {
            covered[3] = slide.at(self.drawn_for);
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

    fn follow(&mut self, event: &MainEvent) {
        match event {
            MainEvent::InitWindow { .. } => self.open(),
            MainEvent::TerminateWindow { .. } => self.close(),
            MainEvent::WindowResized { .. } | MainEvent::ContentRectChanged { .. } => {
                self.resize();
            }
            MainEvent::ConfigChanged { .. } => {
                self.tint_bars();
                if let Some(bridge) = &self.bridge {
                    self.text_scale = bridge.font_scale();
                }
                self.resize();
            }
            MainEvent::RedrawNeeded { .. } => {
                self.resize();
                self.draw();
                self.painter.finish();
            }
            MainEvent::InputAvailable => self.has_input = true,
            MainEvent::Start | MainEvent::Pause => self.dispatch(Input::Life(Life::Inactive)),
            MainEvent::Resume { loader, .. } => {
                if !self.started
                    && let Some(saved) = loader.load()
                {
                    self.session.restore(&saved);
                }
                self.dispatch(Input::Life(Life::Active));
            }
            MainEvent::SaveState { saver, .. } if self.started => {
                aratu_android::keep_state(saver, &self.session.save());
            }
            MainEvent::Stop => self.dispatch(Input::Life(Life::Hidden)),
            MainEvent::LowMemory => self.dispatch(Input::LowMemory),
            MainEvent::Destroy => self.running = false,
            _ => {}
        }
    }

    /// The system gave the activity a surface, at its start or when it comes back.
    fn open(&mut self) {
        let Some(window) = Window::of(&self.activity) else {
            return;
        };
        if let Some(bridge) = self.bridge.clone() {
            self.painter
                .once_on_screen(move || bridge.shown_first_frame());
        }
        self.painter.show(window.clone());
        let view = self.view(&window);
        (self.window, self.seen) = (Some(window), Some(view));
        if !std::mem::replace(&mut self.started, true) {
            self.session.start(view);
        }
        self.draw();
    }

    /// Lets go of the surface before the system takes it.
    fn close(&mut self) {
        if let Some(slide) = self.slide.take_if(|slide| slide.led)
            && let Some(bridge) = &self.bridge
        {
            bridge.move_keyboard(slide.to, 1.0, true);
        }
        if self.window.take().is_some() {
            self.painter.hide();
        }
    }

    fn resize(&mut self) {
        let Some(window) = &self.window else { return };
        let [width, height] = window.size();
        self.painter.resize(width, height);
        self.dispatch(Input::Resize);
    }

    /// Asks for a frame, with the next refresh or, after a rest, once what is heard was dealt with.
    fn ask_for_frame(&mut self) {
        let rested = |begun: Instant| begun.elapsed() > REST;
        let still = self.window.is_some() && self.slide.is_none();
        self.at_once = still && self.begun_at.is_none_or(rested);
        if !self.at_once {
            self.clock.request();
        }
        if self.window.is_some() {
            self.painter.owe();
        }
    }

    /// Hands the app what it heard, with the window's view, or the last one while there is none.
    fn dispatch(&mut self, input: Input) {
        let view = self.window.as_ref().map(|window| self.view(window));
        let Some(view) = view.or(self.seen) else {
            return;
        };
        self.seen = Some(view);
        if self.session.input(view, input) {
            self.ask_for_frame();
        }
        self.settle();
    }

    fn draw(&mut self) {
        let Some(window) = &self.window else { return };
        self.begun_at = Some(Instant::now());
        let view = self.view(window);
        let mut views = Vec::new();
        let mut hear = |news| views.push(news);
        let step = self.session.frame(&mut self.painter, view, &mut hear);
        self.host(views);
        self.leave_touches(matches!(step, Step::Drawn { more: false }));
        if let Some(error) = self.painter.failure() {
            self.failure = Some(error);
            self.running = false;
        }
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

    /// Brings the views that came, and lets go of the ones that left.
    fn host(&mut self, views: Vec<News>) {
        let Some(bridge) = &self.bridge else { return };
        for (number, view) in views {
            match view {
                Some(view) => bridge.bring_guest(number, self.painter.bring_guest(number), view),
                None => {
                    self.painter.leave_guest(number);
                    bridge.leave_guest(number);
                }
            }
        }
    }

    /// Leaves the touches where guests are reached to them, once that holds still.
    fn leave_touches(&mut self, still: bool) {
        let scale = self.scale();
        let reaches = self.session.guest_reaches();
        let (Some(told), Some(bridge)) = (self.openings.follow(reaches, still), &self.bridge)
        else {
            return;
        };
        let opening = |(_, reach): &(u32, HitArea)| Opening {
            sides: inside(reach.rect, scale),
            excluded: reach
                .excluded
                .iter()
                .map(|over| around(*over, scale))
                .collect(),
        };
        let openings: Vec<_> = told.iter().map(opening).collect();
        bridge.open_guests(&openings);
    }

    /// Carries out what the app asked during its last call.
    fn settle(&mut self) {
        if let Some(at) = self.session.take_frame_at() {
            self.wake_at = Some(self.wake_at.map_or(at, |earlier| earlier.min(at)));
        }
        let back = self.session.take_back();
        let input = self.session.take_text_input();
        let aids = input.as_ref();
        let aids = aids.map(|input| self.mirror.follow_aids(input.as_ref()).collect());
        let aids: Vec<Aid> = aids.unwrap_or_default();
        let keyboard = self.session.take_keyboard();
        let buzzes = self.session.take_long_press();
        let scale = self.scale();
        self.back = back.unwrap_or(self.back);
        let Some(bridge) = &self.bridge else { return };
        if let Some(inside) = back {
            bridge.set_goes_back(inside);
        }
        match input {
            Some(Some(input)) => {
                if let Some(input) = self.mirror.follow(&input) {
                    bridge.edit(&edit(input), input_type(input), !input.read_only);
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
                Aid::Menu(Some([x, y, width, height])) => {
                    let sides = [x, y, x + width, y + height];
                    bridge.show_menu(sides.map(|side| (side * scale).round() as i32));
                }
                Aid::Menu(None) => bridge.hide_menu(),
                Aid::Loupe(Some([x, y, width, height])) => {
                    let middle = [x + width / 2.0, y + height / 2.0];
                    bridge.show_loupe(middle.map(|side| side * scale));
                }
                Aid::Loupe(None) => bridge.hide_loupe(),
            }
        }
        if keyboard {
            bridge.show_keyboard();
        }
        if buzzes {
            bridge.buzz();
        }
    }

    /// Draws for a refresh; while the keyboard is on its way, a frame of where it will be.
    fn tick(&mut self, refresh: Instant) {
        let Some(mut slide) = self.slide.take() else {
            self.drawn_for = refresh;
            self.painter.begin_at(refresh, With::Nothing);
            return self.draw();
        };
        if self.painter.is_behind() {
            self.slide = Some(slide);
            return self.ask_for_frame();
        }
        let with = match slide.led {
            true => {
                let sets_off = self.drawn_for == slide.began;
                let most = self.refresh * if sets_off { 1 } else { STRIDE };
                let since = refresh.saturating_duration_since(self.drawn_for);
                slide.hold(since.saturating_sub(most));
                self.drawn_for = refresh;
                self.lead(&slide)
            }
            false => {
                let whole = self.painter.takes().as_nanos() / self.refresh.as_nanos().max(1);
                let ahead = 1 + u32::try_from(whole).unwrap_or(AHEAD).min(AHEAD);
                self.drawn_for = refresh + self.refresh * ahead;
                With::Followed(self.drawn_for - self.refresh / 2)
            }
        };
        let over = slide.is_over(self.drawn_for);
        self.slide = Some(slide);
        self.painter.begin_at(refresh, with);
        self.draw();
        self.painter.end();
        match over {
            true => self.slide = None,
            false => self.ask_for_frame(),
        }
    }

    /// Has the keyboard go where the frame that is begun makes room for it.
    fn lead(&self, slide: &Slide) -> With {
        let Some(bridge) = self.bridge.clone() else {
            return With::Nothing;
        };
        let when = self.drawn_for;
        let (covered, part, over) = (
            slide.keyboard_at(when),
            slide.part(when),
            slide.is_over(when),
        );
        With::Led {
            refresh: self.refresh,
            moves: Box::new(move || bridge.move_keyboard(covered, part, over)),
        }
    }

    /// Has frames go with the keyboard from now on, on from where they have it if they lead it.
    fn set_off(&mut self, way: Way) {
        let led = way.began.is_none();
        let from = match &self.slide {
            Some(slide) if slide.led && led => slide.keyboard_at(self.drawn_for),
            _ => way.from,
        };
        let to = way.to.unwrap_or(from);
        if led {
            self.drawn_for = Instant::now();
        }
        self.refresh = way.refresh;
        self.edges = self.edges.map(|[left, top, right, _]| {
            let covered = to.max(way.least);
            [left, top, right, covered]
        });
        self.slide = Some(Slide {
            from,
            to,
            least: way.least,
            began: way.began.unwrap_or(self.drawn_for),
            lasts: way.lasts,
            curve: way.curve,
            led,
        });
        self.ask_for_frame();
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
                    (self.edges, self.slide) = (Some(edges), None);
                    Input::Resize
                }
                Event::Slides(way) => {
                    self.set_off(way);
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
                    self.reading = on;
                    self.numbers = Numbers::default();
                    self.session.tell_again();
                    continue;
                }
                Event::Asked(number, action, text) => {
                    let action = match action {
                        0 => AccessAction::Activate,
                        1 => AccessAction::PageBack,
                        2 => AccessAction::PageOn,
                        3 => AccessAction::Reveal,
                        5 => AccessAction::Step(true),
                        6 => AccessAction::Step(false),
                        _ => AccessAction::Write(text),
                    };
                    self.assist(number, action);
                    continue;
                }
                Event::Opened(link) => {
                    self.session.open(&link);
                    self.ask_for_frame();
                    continue;
                }
                Event::GuestDrew(serial) => {
                    self.painter.guest_drew(serial);
                    continue;
                }
                Event::Marked(number, color, width) => {
                    let [alpha, red, green, blue] = color.to_be_bytes();
                    let color = Rgba([red, green, blue, alpha]);
                    let width = width as f32 / self.scale();
                    self.assist(number, AccessAction::Mark { color, width });
                    continue;
                }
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

    /// Hands what fingers do to the guest the first of them came down on; `false` if on none.
    fn touch_guest(&mut self, event: &MotionEvent) -> bool {
        let action = event.action();
        if action == MotionAction::Down {
            let (scale, finger) = (self.scale(), event.pointer_at_index(0));
            let at = [finger.x() / scale, finger.y() / scale];
            self.touched = self.session.guest_at(at).map(|(number, _)| number);
        }
        let (Some(number), Some(bridge)) = (self.touched, &self.bridge) else {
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
            self.touched = None;
        }
        true
    }

    /// Passes on what each pointer did, under the number the system gives it.
    fn hear_motion(&mut self, event: &MotionEvent) -> InputStatus {
        if self.touch_guest(event) {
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
