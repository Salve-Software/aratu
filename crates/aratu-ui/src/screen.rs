use std::time::{Duration, Instant};

use aratu_scene::{HitArea, Rgba, Scene};
use aratu_shell::{
    Access, AccessAction, App, Cx, Haptic, Input, Key, Pointer, Preferences, Tick, TracePoint, View,
};
use aratu_text::FontFamily;

#[cfg(feature = "hosted")]
use crate::apps::OpenApp;
use crate::host::keyboard::KeyboardRequest;
use crate::host::{
    access, baking, environment, flush, gestures, keyboard, look_ahead, mounting, native_views,
    pinches, rest, scrolling, text_input, wishes,
};
use crate::net::network;
use crate::root::{Build, NewVersion, Root, take_new_version};
use crate::tape;
use crate::tape::calls::Call;
use crate::tape::{gate, recorder};
use crate::written::relative;
use crate::{
    animation, back, bars, clock, clocks, frame_time, language, link, place, root, saved, task,
    timer, today, unseen,
};

pub(crate) struct ScreenApp<F> {
    build: Option<Build>,
    root: Option<Root>,
    font: Option<&'static FontFamily>,
    on_frame: F,
    started: Instant,
    view: Option<View>,
    caret: Option<[f32; 4]>,
    menu: Option<[f32; 4]>,
    revision: u64,
    back: bool,
    #[cfg(feature = "hosted")]
    place: Option<OpenApp>,
}

impl<F> ScreenApp<F> {
    pub(crate) fn new(build: Build, font: Option<&'static FontFamily>, on_frame: F) -> Self {
        Self {
            build: Some(build),
            root: None,
            font,
            on_frame,
            started: clock::now(),
            view: None,
            caret: None,
            menu: None,
            revision: 0,
            back: false,
            #[cfg(feature = "hosted")]
            place: None,
        }
    }

    #[cfg(feature = "hosted")]
    pub(crate) fn one_of_several(self, place: OpenApp) -> Self {
        Self {
            place: Some(place),
            ..self
        }
    }

    fn seconds_at(&self, time: Instant) -> f64 {
        let since_start = time.saturating_duration_since(self.started);
        since_start.as_secs_f64()
    }

    fn flush(&mut self, cx: &mut Cx) {
        self.lay_out(cx);
        if let Some(version) = take_new_version() {
            self.replace_root(cx, version);
            self.lay_out(cx);
        }
    }

    fn lay_out(&mut self, cx: &mut Cx) {
        task::run_ready();
        let view = cx.view;
        if self.view.replace(view) != Some(view) {
            set_environment(&view);
        }
        flush::flush(cx.scene, view.width, view.height, view.scale);
    }

    fn replace_root(&mut self, cx: &mut Cx, version: NewVersion) {
        let Some(root) = &mut self.root else { return };
        recorder::begin_again(cx, saved::save);
        environment::set_font(version.config.font);
        (version.on_done)(root.replace(cx.scene, version.build));
        cx.set_config(version.config);
        text_input::tell_of_field(cx);
        (self.caret, self.menu) = (None, None);
    }

    fn end_call(&mut self, cx: &mut Cx) {
        if cx.scene.is_dirty() {
            cx.access_changed();
        }
        let wishes = wishes::end_call();
        let field = (wishes.caret, wishes.menu, wishes.fields_revision);
        if field != (self.caret, self.menu, self.revision) {
            (self.caret, self.menu, self.revision) = field;
            text_input::tell_of_field(cx);
        }
        if wishes.has_requests {
            pass_requests(cx);
        }
        let back = back::can_go_back();
        if back != self.back {
            self.back = back;
            cx.set_can_go_back(back);
        }
        let in_app = |due| self.started + Duration::from_secs_f64(due);
        let still_at = animation::next_wake();
        let sharpen_at = (wishes.sharpen_at).map(|at| still_at.map_or(at, |still| at.max(still)));
        let calls = [
            wishes.next_call,
            wishes.long_press.map(in_app),
            still_at,
            sharpen_at,
            timer::next(),
        ];
        for at in calls.into_iter().flatten() {
            cx.request_frame_at(at);
        }
        let moves = wishes.needs_frame || animation::needs_frames();
        if moves {
            cx.request_frame();
        }
        bars::look(cx.scene, &cx.view, moves, still_at);
    }
}

fn pass_requests(cx: &mut Cx) {
    let requests = wishes::take_requests();
    for (number, view) in requests.native_views {
        match view {
            Some(view) => cx.add_native_view(number, view),
            None => cx.remove_native_view(number),
        }
    }
    match requests.keyboard {
        Some(KeyboardRequest::Show) => cx.show_keyboard(),
        Some(KeyboardRequest::Hide) => cx.hide_keyboard(),
        None => {}
    }
    if let Some(form) = requests.form {
        (form.tell)(cx);
    }
    if requests.shows_another_screen {
        cx.screen_changed();
    } else if requests.says_something_else {
        cx.access_changed();
    }
}

impl<F: FnMut(Tick) -> bool> App for ScreenApp<F> {
    fn start(&mut self, cx: &mut Cx) {
        unseen::set_open(true);
        gate::set_waker(cx.waker());
        recorder::begin_call(cx, |_| Call::Start);
        rest::set_waker(cx.waker());
        task::set_waker(cx.waker());
        environment::set_font(self.font);
        set_environment(&cx.view);
        root::open(|| {
            if let Some(build) = self.build.take() {
                let mount = || Root::mount(cx.scene, build);
                self.root = Some(aratu_shell::trace::in_span(c"mount", mount));
            }
            self.lay_out(cx);
        });
        recorder::end_call(cx.scene);
    }

    fn input(&mut self, cx: &mut Cx, input: Input) {
        recorder::begin_call(cx, |_| Call::Input(text_input::without_secrets(&input)));
        begin_call();
        let now = self.seconds_at(cx.input_time());
        let moves = matches!(
            input,
            Input::Down { .. } | Input::Scroll { .. } | Input::Pinch { .. }
        );
        if moves && baking::is_baked() {
            baking::unbake();
            self.lay_out(cx);
        }
        match input {
            Input::Down { x, y, pointer } => {
                recorder::note_touch(cx.scene, [x, y]);
                if gestures::finger_down(cx.scene, pointer, [x, y], now) {
                    cx.show_keyboard();
                }
                gestures::count_hold_from(pointer, self.seconds_at(clock::now()));
                if gestures::is_taken(pointer) {
                    cx.follow_closely(pointer);
                }
            }
            Input::Move { x, y, pointer } => gestures::finger_move(pointer, [x, y], now),
            Input::Up { x, y, pointer } => {
                let lifted = gestures::finger_up(cx.scene, pointer, [x, y], now);
                if lifted.is_scrolling {
                    cx.request_frame();
                }
                if lifted.focuses_field {
                    cx.show_keyboard();
                }
            }
            Input::Cancel => {
                if gestures::pointer_cancel(now) {
                    cx.request_frame();
                }
            }
            Input::StatusBar => scrolling::scroll_to_top(),
            Input::Back => {
                back::go_back();
            }
            Input::BackPreview(step) => back::preview(step),
            Input::Key {
                key: Key::Character('['),
                modifiers,
            } if modifiers.command && back::go_back() => {}
            Input::Scroll { x, y, dx, dy } => {
                scrolling::scroll_at(cx.scene, x, y, -dx, -dy);
            }
            Input::Pinch { x, y, scale, turn } => {
                pinches::spread(cx.scene, [x, y], scale, turn, now);
            }
            Input::PinchEnd => pinches::spread_ended(now),
            Input::AppState(life) => environment::set_app_state(cx.scene, life),
            Input::LowMemory => environment::free_memory(cx.scene),
            Input::Key { key, modifiers } => text_input::key(key, modifiers),
            Input::Text(text) => text_input::type_text(&text),
            Input::Compose(text) => text_input::compose(&text),
            Input::Edit(state) => text_input::restore(state),
            Input::Fill { field, text } => text_input::fill_in(field, &text),
            Input::FocusField(field) => text_input::focus(field),
            Input::FocusLost => text_input::leave_field(),
            Input::NativeField { view, frame } => native_views::write_in(view, frame),
            Input::MenuClosed => text_input::close_menu(),
            Input::Woken => timer::run_due(clock::now()),
            Input::Resize => {}
        }
        self.flush(cx);
        self.end_call(cx);
        recorder::end_call(cx.scene);
    }

    fn traced(&mut self, cx: &mut Cx, pointer: Pointer, points: &[TracePoint]) {
        recorder::begin_call(cx, |at| {
            let points = points.iter().map(|point| (point.at, at(point.time)));
            Call::Traced(pointer, points.collect())
        });
        begin_call();
        let points = points.iter();
        let points = points.map(|point| (point.at, self.seconds_at(point.time)));
        let seen = cx.seen_at().map(|seen| self.seconds_at(seen));
        gestures::finger_traced(pointer, points, seen);
        self.flush(cx);
        self.end_call(cx);
        recorder::end_call(cx.scene);
    }

    fn access(&mut self) -> Vec<Access> {
        let _call = recorder::note_call(|| Call::Read);
        access::elements()
    }

    fn native_view_at(&mut self, scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
        native_views::native_view_at(scene, x, y)
    }

    fn glass_at(&mut self, scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
        native_views::glass_at(scene, x, y)
    }

    fn native_view_hit_areas(&mut self, scene: &Scene) -> Vec<(u32, HitArea)> {
        native_views::native_view_hit_areas(scene)
    }

    fn can_drag_around(&mut self, view: u32, travel: [f32; 2]) -> bool {
        native_views::can_drag_around(view, travel)
    }

    fn keyboard_reach(&mut self, pointer: Pointer, to: [f32; 2]) -> Option<f32> {
        keyboard::keyboard_reach(pointer, to)
    }

    fn color_under(&mut self, view: u32) -> Rgba {
        native_views::color_under(view)
    }

    fn save_state(&mut self) -> Vec<u8> {
        saved::save()
    }

    fn restore_state(&mut self, saved: &[u8]) {
        let _call = recorder::note_call(|| Call::Restore(saved.to_vec()));
        saved::restore(saved);
    }

    fn open_link(&mut self, link: &str) {
        let _call = recorder::note_call(|| Call::Link(link.to_owned()));
        link::open(link);
    }

    fn set_preferences(&mut self, now: Preferences) {
        let _call = recorder::note_call(|| Call::Prefer(now));
        environment::set_preferences(now);
    }

    #[cfg(feature = "hosted")]
    fn set_current(&mut self, is_current: bool) {
        match &mut self.place {
            Some(place) if is_current => place.begin_turns(),
            Some(place) => place.end_turns(),
            None => {}
        }
    }

    #[cfg(feature = "hosted")]
    fn takes_drag(&mut self, scene: &Scene, at: [f32; 2], travel: [f32; 2]) -> bool {
        gestures::takes_drag(scene, at, travel)
    }

    fn end(&mut self, scene: &mut Scene) {
        #[cfg(feature = "hosted")]
        environment::tell_what_keeps_values();
        if let Some(root) = self.root.take() {
            root.unmount(scene);
        }
        timer::run_at_end();
        forget_app();
        unseen::set_open(false);
        tape::stop();
    }

    fn access_action(&mut self, cx: &mut Cx, id: u64, action: AccessAction) {
        recorder::begin_call(cx, |_| Call::Act(id, action.clone()));
        recorder::note_action(id, &action);
        begin_call();
        baking::unbake();
        access::perform(id, action);
        self.flush(cx);
        self.end_call(cx);
        recorder::end_call(cx.scene);
    }

    fn frame(&mut self, cx: &mut Cx, tick: Tick) -> bool {
        recorder::begin_call(cx, |_| Call::Frame(tick.delta));
        begin_call();
        frame_time::note(tick.previous);
        let now = self.seconds_at(clock::now());
        let fired = gestures::fire_long_presses(now);
        if fired && cfg!(target_os = "android") {
            aratu_shell::haptic(Haptic::Heavy);
        }
        text_input::autoscroll(clock::now());
        timer::run_due(clock::now());
        let seen = cx.seen_at().map(|seen| self.seconds_at(seen));
        let is_ahead = gestures::leads_go_on(seen);
        let animating = (self.on_frame)(tick);
        scrolling::advance_inertia(tick.delta.as_secs_f32(), Some(now));
        animation::advance_frame(tick.delta.as_secs_f32());
        self.flush(cx);
        if !animating {
            aratu_shell::trace::in_span(c"bake", || baking::bake(cx.scene));
        }
        self.end_call(cx);
        if is_ahead {
            cx.request_frame();
        }
        recorder::end_call(cx.scene);
        animating
    }
}

pub(crate) fn forget_app() {
    mounting::reset();
    forget_unowned();
}

// What belongs to no scope would go on in the next app of this thread.
pub(crate) fn forget_unowned() {
    rest::forget_waker();
    task::reset();
    timer::reset();
    back::reset();
    link::reset();
    saved::reset();
    environment::reset_app_state();
    language::forget();
    today::forget();
    relative::forget();
    place::forget();
    clocks::forget();
    network::forget();
    bars::forget();
    frame_time::forget();
}

fn begin_call() {
    rest::begin_call();
    today::tell_if_another_began();
    baking::update_signals(clock::now());
}

fn set_environment(view: &View) {
    environment::set_window_size([view.width, view.height]);
    environment::set_bottom_bar(view.bottom_bar);
    environment::set_safe_area(view.safe_area);
    environment::set_appearance(view.appearance);
    environment::set_text_scale(view.text_scale);
    environment::set_display_scale(view.scale);
    look_ahead::set_distance(view.drawn_ahead);
}
