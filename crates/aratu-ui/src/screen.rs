//! The app as the shell runs it: what the system tells goes to who takes it, and what changed to the
//! scene.

use std::time::{Duration, Instant};

use aratu_scene::{HitArea, Scene};
use aratu_shell::{Access, AccessAction, App, Cx, Input, Key, Tick};
use aratu_text::FontFamily;

use crate::host::{
    access, baking, compact, detail, gestures, glide, guests, indicator, mounting, pictures,
    pinches, placing, scrolling, surroundings, writing,
};
use crate::{Element, animation, back, clock, link, saved, task, timer};

pub(crate) struct Screen<R, F> {
    root: Option<R>,
    font: Option<&'static FontFamily>,
    on_frame: F,
    started: Instant,
    caret: Option<[f32; 4]>,
    menu: Option<[f32; 4]>,
    revision: u64,
    back: bool,
}

impl<R, F> Screen<R, F> {
    /// An app whose screen `root` builds, with texts in `font` unless they ask for another.
    pub(crate) fn new(root: R, font: Option<&'static FontFamily>, on_frame: F) -> Self {
        Self {
            root: Some(root),
            font,
            on_frame,
            started: clock::now(),
            caret: None,
            menu: None,
            revision: 0,
            back: false,
        }
    }

    /// Tells the shell what changed in the caret, the way back and what is read, and when to wake.
    fn follow_caret(&mut self, cx: &mut Cx) {
        if cx.scene.is_dirty() {
            cx.access_changed();
        }
        let (caret, blink) = writing::caret();
        let (menu, revision) = (writing::menu(), writing::fields_revision());
        if (caret, menu, revision) != (self.caret, self.menu, self.revision) {
            (self.caret, self.menu, self.revision) = (caret, menu, revision);
            cx.set_text_input(writing::text_input());
        }
        for (number, view) in guests::guest_news() {
            match view {
                Some(view) => cx.show_view(number, view),
                None => cx.drop_view(number),
            }
        }
        if writing::take_summons() {
            cx.show_keyboard();
        }
        if access::take_screen() {
            cx.screen_changed();
        }
        let back = back::leads_somewhere();
        if back != self.back {
            self.back = back;
            cx.set_back(back);
        }
        let hold = gestures::hold_due().map(|due| self.started + Duration::from_secs_f64(due));
        let rest = animation::baked_until();
        let wakes = [
            blink,
            hold,
            rest,
            glide::glide_due(),
            indicator::thumb_due(),
            detail::sharpen_due(),
            compact::compact_due(),
            writing::pull_due(),
            timer::next(),
        ];
        for at in wakes.into_iter().flatten() {
            cx.request_frame_at(at);
        }
        if animation::running() || scrolling::is_coasting() {
            cx.request_frame();
        }
    }
}

impl<R: FnOnce() -> Element, F: FnMut(Tick) -> bool> App for Screen<R, F> {
    fn start(&mut self, cx: &mut Cx) {
        pictures::set_waker(cx.waker());
        task::set_waker(cx.waker());
        surroundings::set_font(self.font);
        surroundings::set_safe_area(cx.view.safe_area);
        surroundings::set_appearance(cx.view.appearance);
        surroundings::set_text_scale(cx.view.text_scale);
        if let Some(root) = self.root.take() {
            aratu_shell::trace::within(c"mount", || mounting::mount(cx.scene, root()));
        }
        flush(cx);
    }

    fn input(&mut self, cx: &mut Cx, input: Input) {
        let now = self.started.elapsed().as_secs_f64();
        baking::catch_up(clock::now());
        let moves = matches!(
            input,
            Input::Down { .. } | Input::Scroll { .. } | Input::Pinch { .. }
        );
        if moves && baking::is_told() {
            baking::thaw();
            flush(cx);
        }
        match input {
            Input::Down { x, y, pointer } => {
                if gestures::finger_down(cx.scene, pointer, [x, y], now) {
                    cx.show_keyboard();
                }
            }
            Input::Move { x, y, pointer } => gestures::finger_move(pointer, [x, y], now),
            Input::Up { x, y, pointer } => {
                let lifted = gestures::finger_up(cx.scene, pointer, [x, y], now);
                if lifted.coasting {
                    cx.request_frame();
                }
                if lifted.field {
                    cx.show_keyboard();
                }
            }
            Input::Cancel => {
                if gestures::pointer_cancel() {
                    cx.request_frame();
                }
            }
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
            Input::Life(life) => surroundings::set_life(cx.scene, life),
            Input::LowMemory => surroundings::let_go(cx.scene),
            Input::Key { key, modifiers } => writing::key(key, modifiers),
            Input::Text(text) => writing::type_text(&text),
            Input::Compose(text) => writing::compose(&text),
            Input::Edit(state) => writing::restore(state),
            Input::MenuClosed => writing::close_menu(),
            Input::Woken => timer::run_due(clock::now()),
            Input::Resize => {}
        }
        flush(cx);
        self.follow_caret(cx);
    }

    fn access(&mut self) -> Vec<Access> {
        access::access()
    }

    fn guest_at(&mut self, scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
        guests::guest_at(scene, x, y)
    }

    fn guest_reaches(&mut self, scene: &Scene) -> Vec<(u32, HitArea)> {
        guests::guest_reaches(scene)
    }

    fn save(&mut self) -> Vec<u8> {
        saved::save()
    }

    fn restore(&mut self, saved: &[u8]) {
        saved::restore(saved);
    }

    fn open(&mut self, link: &str) {
        link::open(link);
    }

    fn assist(&mut self, cx: &mut Cx, id: u64, action: AccessAction) {
        baking::catch_up(clock::now());
        baking::thaw();
        access::assist(id, action);
        flush(cx);
        self.follow_caret(cx);
    }

    fn frame(&mut self, cx: &mut Cx, tick: Tick) -> bool {
        baking::catch_up(clock::now());
        if gestures::hold(self.started.elapsed().as_secs_f64()) {
            cx.long_pressed();
        }
        writing::pull_on(clock::now());
        timer::run_due(clock::now());
        let animating = (self.on_frame)(tick);
        scrolling::coast_at(
            tick.delta.as_secs_f32(),
            self.started.elapsed().as_secs_f64(),
        );
        animation::advance_frame(tick.delta.as_secs_f32());
        flush(cx);
        if !animating {
            aratu_shell::trace::within(c"bake", || baking::bake(cx.scene));
        }
        self.follow_caret(cx);
        animating
    }
}

/// Has what waits for nothing more run, and what it changed show in the scene.
pub(crate) fn flush(cx: &mut Cx) {
    task::run_ready();
    surroundings::set_safe_area(cx.view.safe_area);
    surroundings::set_appearance(cx.view.appearance);
    surroundings::set_text_scale(cx.view.text_scale);
    placing::flush(cx.scene, cx.view.width, cx.view.height, cx.view.scale);
}
