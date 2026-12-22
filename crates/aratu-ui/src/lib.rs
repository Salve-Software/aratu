//! Elements, layout and reactive properties on top of the scene.

#![cfg_attr(
    target_os = "android",
    allow(
        clippy::missing_const_for_thread_local,
        reason = "the macro expands to it where thread locals are not native"
    )
)]

#[cfg(test)]
mod access_tests;
mod animation;
mod back;
mod background;
#[cfg(test)]
mod baking_tests;
mod clock;
mod editing;
mod element;
#[cfg(test)]
mod field_tests;
#[cfg(test)]
mod finger_tests;
#[cfg(test)]
mod gesture_tests;
#[cfg(test)]
mod glide_tests;
#[cfg(test)]
mod handle_tests;
mod headless;
mod heights;
mod host;
#[cfg(test)]
mod icon_tests;
#[cfg(test)]
mod image_tests;
#[cfg(test)]
mod key_tests;
#[cfg(test)]
mod layout_tests;
mod link;
#[cfg(test)]
mod list_tests;
mod listen;
#[cfg(test)]
mod mark_tests;
#[cfg(test)]
mod memory_tests;
mod native;
#[cfg(test)]
mod native_tests;
pub mod net;
#[cfg(test)]
mod net_tests;
#[cfg(test)]
mod overlay_tests;
#[cfg(test)]
mod page_tests;
#[cfg(test)]
mod press_tests;
#[cfg(test)]
mod random_tests;
mod rich;
#[cfg(test)]
mod rich_tests;
mod saved;
#[cfg(test)]
mod scroll_tests;
mod sections;
#[cfg(test)]
mod selectable_tests;
#[cfg(test)]
mod shift_tests;
mod spring;
mod stack;
#[cfg(test)]
mod stack_tests;
#[cfg(test)]
mod sticky_tests;
#[cfg(test)]
mod stretch_tests;
mod task;
#[cfg(test)]
mod task_tests;
#[cfg(test)]
mod text_tests;
mod timer;
#[cfg(test)]
mod transform_tests;
mod transition;
#[cfg(test)]
mod transition_tests;
#[cfg(test)]
mod trim_tests;
mod zoom;

use std::time::{Duration, Instant};

use aratu_scene::{Reach, Scene};
use aratu_shell::{Access, AccessAction, App, Cx, Input};

use crate::host::{
    access, baking, compact, detail, gestures, glide, guests, indicator, mounting, pictures,
    pinches, placing, scrolling, surroundings, writing,
};

pub use aratu_layout::{Align, Justify};
pub use aratu_reactive::{
    Memo, Signal, batch, context, effect, memo, on_cleanup, provide, signal, untrack,
};
pub use aratu_scene::{Corners, Image, Rgba};
pub use aratu_shell::{
    Appearance, Config, Error, Insets, Key, Keyboard, Life, Modifiers, NativeView, Report, Role,
    Tick, android_main,
};
pub use aratu_text::{Align as TextAlign, FontFamily, Icon, Weight};

pub use animation::{animate, spring, spring_from, stop_animation};
pub use back::on_back;
pub use background::{Background, background};
pub use element::{
    Element, Fit, Fixed, Gradient, ImageSource, IntoProp, Reactive, Shadow, column,
    horizontal_scroll, icon, image, list, measured_list, row, scroll, show, text, text_area,
    text_input, variable_list,
};
pub use headless::Headless;
pub use host::gestures::{Pan, PanAxis, PanPhase, Tapped};
pub use host::pinches::Pinch;
pub use host::scrolling::fling;
pub use host::surroundings::{appearance, life, safe_area, text_scale};
pub use link::on_link;
pub use listen::{Replier, Reply, Teller, listen, reply};
pub use native::native;
pub use net::fetch;
pub use rich::{Span, rich, span};
pub use saved::saved;
pub use sections::{Section, SectionRow, section_list};
pub use spring::Spring;
pub use stack::{Stack, stack};
pub use task::{Sleep, Task, sleep, spawn};
pub use timer::{Timer, after};
pub use transition::Transition;

/// Mounts `root` in a scene with no window, already laid out; for tests and screenshots.
pub fn mount(scene: &mut Scene, root: Element, width: f32, height: f32, scale: f32) {
    mounting::mount(scene, root);
    placing::flush(scene, width, height, scale);
}

/// Mounts the screen returned by `root` and runs until the window closes.
pub fn run(config: Config, root: impl FnOnce() -> Element + 'static) -> Result<Report, Error> {
    run_with(config, root, |_| false)
}

/// Like `run`, calling `on_frame` before each frame; returning `true` asks for the next one.
pub fn run_with(
    config: Config,
    root: impl FnOnce() -> Element + 'static,
    on_frame: impl FnMut(Tick) -> bool + 'static,
) -> Result<Report, Error> {
    let font = config.font;
    aratu_shell::run(
        config,
        Screen {
            root: Some(root),
            font,
            on_frame,
            started: clock::now(),
            caret: None,
            menu: None,
            revision: 0,
            back: false,
        },
    )
}

struct Screen<R, F> {
    root: Option<R>,
    font: Option<&'static FontFamily>,
    on_frame: F,
    started: Instant,
    caret: Option<[f32; 4]>,
    menu: Option<[f32; 4]>,
    revision: u64,
    back: bool,
}

/// Has what waits for nothing more run, and what it changed show in the scene.
fn flush(cx: &mut Cx) {
    task::run_ready();
    surroundings::set_safe_area(cx.view.safe_area);
    surroundings::set_appearance(cx.view.appearance);
    surroundings::set_text_scale(cx.view.text_scale);
    placing::flush(cx.scene, cx.view.width, cx.view.height, cx.view.scale);
}

impl<R, F> Screen<R, F> {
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

    fn guest_reaches(&mut self, scene: &Scene) -> Vec<(u32, Reach)> {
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use aratu_scene::{QuadStyle, Rect, Scene};

    use super::*;
    use crate::host::{access, gestures, mounting, placing, scrolling, surroundings, testing};

    const RED: Rgba = Rgba::rgb(255, 0, 0);
    const GREEN: Rgba = Rgba::rgb(0, 255, 0);
    const BLUE: Rgba = Rgba::rgb(0, 0, 255);

    fn quad_at(scene: &Scene, x: f32, y: f32) -> (Rect, QuadStyle) {
        let hit = scene.hit_test(x, y).expect("a quad under the point");
        let layer = &scene[hit.layer];
        (
            layer.quads.rect(hit.quad).unwrap(),
            layer.quads.style(hit.quad).unwrap(),
        )
    }

    fn settle(scene: &mut Scene) {
        for layer in scene.layers_mut() {
            layer.quads.flush_rects(|_, _| {});
            layer.quads.flush_styles(|_, _| {});
            layer.take_offset_change();
            layer.take_clip_change();
        }
        scene.take_reorder();
    }

    /// A 20-point header, ten 30-point rows that scroll, and a 10-point footer.
    fn framed_list() -> Element {
        column()
            .fill()
            .child(row().height(20.0).background(BLUE))
            .child(
                scroll()
                    .overscroll(false)
                    .children((0..10).map(|_| row().height(30.0).background(RED))),
            )
            .child(row().height(10.0).background(GREEN))
    }

    #[test]
    fn a_color_that_reads_the_appearance_follows_it_from_the_first_frame() {
        let mut scene = Scene::new();
        let shade = || match appearance() {
            Appearance::Light => GREEN,
            Appearance::Dark => BLUE,
        };
        let edge = move || match appearance() {
            Appearance::Light => RED,
            Appearance::Dark => GREEN,
        };
        surroundings::set_appearance(Appearance::Dark);
        let root = column().fill().background(shade).border(2.0, edge);
        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        let style = quad_at(&scene, 50.0, 50.0).1;
        assert_eq!((style.fill, style.border_color), (BLUE, GREEN));

        surroundings::set_appearance(Appearance::Light);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        let style = quad_at(&scene, 50.0, 50.0).1;
        assert_eq!((style.fill, style.border_color), (GREEN, RED));
    }

    /// The heights of the texts read on the screen, and of the field.
    fn heights() -> Vec<f32> {
        access::access().iter().map(|read| read.frame[3]).collect()
    }

    #[test]
    fn texts_are_as_large_as_the_user_asks_from_the_first_frame() {
        let mut scene = Scene::new();
        let written = signal(String::new());
        let root = column().child(text("Crab").font_size(20.0)).child(
            text_area(written)
                .line_height(20.0)
                .min_lines(3)
                .placeholder("Notes"),
        );
        surroundings::set_text_scale(1.5);
        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 300.0, 400.0, 1.0);
        assert_eq!(
            heights(),
            [38.0, 90.0],
            "25 and 20 points a line, half again"
        );

        surroundings::set_text_scale(1.0);
        placing::flush(&mut scene, 300.0, 400.0, 1.0);
        assert_eq!(heights(), [25.0, 60.0]);
        assert_eq!(text_scale(), 1.0);
    }

    #[test]
    fn what_reads_where_the_app_stands_runs_again_when_it_moves() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, column());
        let heard = Rc::new(std::cell::RefCell::new(Vec::new()));
        let told = Rc::clone(&heard);
        let _watch = aratu_reactive::effect(move || told.borrow_mut().push(life()));
        for now in [Life::Inactive, Life::Inactive, Life::Hidden, Life::Active] {
            surroundings::set_life(&mut scene, now);
        }
        assert_eq!(
            *heard.borrow(),
            [Life::Active, Life::Inactive, Life::Hidden, Life::Active]
        );
    }

    #[test]
    fn a_scroll_element_shows_its_children_only_inside_its_box() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, framed_list());
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        assert_eq!(
            quad_at(&scene, 50.0, 25.0).0,
            Rect::new(0.0, 20.0, 100.0, 30.0)
        );
        assert_eq!(quad_at(&scene, 50.0, 85.0).1.fill, RED, "the third row");
        assert_eq!(
            quad_at(&scene, 50.0, 95.0).1.fill,
            GREEN,
            "the rows that do not fit are cut where the footer starts"
        );
    }

    #[test]
    fn scrolling_moves_a_layer_and_places_no_node() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, framed_list());
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        settle(&mut scene);

        assert!(scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 45.0));
        assert_eq!(placing::flush(&mut scene, 100.0, 100.0, 1.0), 0);

        assert_eq!(
            quad_at(&scene, 50.0, 25.0).0,
            Rect::new(0.0, 50.0, 100.0, 30.0),
            "the second row is under the point now"
        );
        let content = scene.hit_test(50.0, 25.0).unwrap().layer;
        assert_eq!(scene[content].offset(), [0.0, -45.0]);
        assert!(
            !scene[content].quads.is_dirty(),
            "no rectangle was rewritten"
        );
    }

    #[test]
    fn scrolling_stops_at_both_ends() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, framed_list());
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        assert!(scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 1_000.0));
        assert!(
            !scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 1.0),
            "already at the end"
        );
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(
            quad_at(&scene, 50.0, 85.0).0,
            Rect::new(0.0, 290.0, 100.0, 30.0),
            "the last row ends where the box ends"
        );

        assert!(scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, -1_000.0));
        assert!(
            !scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, -1.0),
            "already at the start"
        );
        assert!(
            !scrolling::scroll_at(&scene, 50.0, 10.0, 0.0, 10.0),
            "the header does not scroll"
        );
    }

    /// A hundred 30-point rows scrolling in the whole view.
    fn long_list() -> Element {
        scroll()
            .fill()
            .children((0..100).map(|_| row().height(30.0).background(RED)))
    }

    /// A touch that goes down at `from`, travels up 80 points in 80 ms and lifts.
    fn fling(scene: &Scene, from: f32) -> bool {
        gestures::drag_begin(scene, 50.0, from, 0.0);
        for step in 1..=8 {
            gestures::drag_move(50.0, from - 10.0 * step as f32, 0.01 * f64::from(step));
        }
        gestures::drag_end(0.08)
    }

    fn scrolled(scene: &mut Scene, layer: usize) -> f32 {
        placing::flush(scene, 100.0, 100.0, 1.0);
        -scene.layers()[layer].offset()[1]
    }

    #[test]
    fn a_touch_scrolls_once_it_travels_past_the_slop() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, long_list());
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        assert!(!gestures::drag_begin(&scene, 50.0, 80.0, 0.0));
        assert!(
            !gestures::drag_move(50.0, 75.0, 0.01),
            "five points is still a tap"
        );
        assert!(gestures::drag_move(50.0, 60.0, 0.02), "twenty is a scroll");
        assert_eq!(scrolled(&mut scene, 1), 0.0, "which starts from here");

        assert!(gestures::drag_move(50.0, 40.0, 0.03));
        assert_eq!(scrolled(&mut scene, 1), 20.0);
    }

    #[test]
    fn a_fast_release_coasts_and_comes_to_rest() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, long_list());
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        assert!(fling(&scene, 90.0), "1,000 points per second");
        let released = scrolled(&mut scene, 1);
        assert_eq!(released, 70.0);

        let mut frames = 0;
        while testing::coast(1.0 / 120.0) {
            frames += 1;
            assert!(frames < 2_000, "it never came to rest");
        }
        let coasted = scrolled(&mut scene, 1) - released;
        let expected = if cfg!(target_os = "android") {
            194.0..=195.0
        } else {
            494.0..=495.0
        };
        assert!(
            expected.contains(&coasted),
            "a release at 1,000 points per second should coast {expected:?}, got {coasted}"
        );
    }

    #[test]
    fn a_touch_stops_content_that_is_coasting() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, long_list());
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert!(fling(&scene, 90.0));
        assert!(testing::coast(1.0 / 120.0));

        assert!(
            gestures::drag_begin(&scene, 50.0, 50.0, 1.0),
            "the touch caught it"
        );

        assert!(!testing::coast(1.0 / 120.0));
        assert!(
            !gestures::drag_end(1.2),
            "lifting without moving leaves it at rest"
        );
    }

    #[test]
    fn a_fling_starts_at_release_even_if_the_last_frame_was_long_ago() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, long_list());
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert!(fling(&scene, 90.0));
        let released = scrolled(&mut scene, 1);
        assert!(scrolling::coast_at(30.0, 0.09));
        let traveled = scrolled(&mut scene, 1) - released;
        assert!((8.0..=11.0).contains(&traveled));
    }

    #[test]
    fn coasting_ends_where_the_content_ends() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, framed_list());
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert!(fling(&scene, 85.0));

        let mut frames = 0;
        while testing::coast(1.0 / 120.0) {
            frames += 1;
        }

        assert_eq!(scrolled(&mut scene, 1), 230.0);
        assert!(
            frames < 60,
            "it stopped at the edge instead of pushing on it"
        );
    }

    #[test]
    fn a_position_signal_follows_the_scrolling_and_leads_it() {
        let mut scene = Scene::new();
        let position = signal(0.0_f64);
        let rows = (0..10).map(|_| row().height(30.0).background(RED));
        let root = column()
            .fill()
            .child(scroll().position(position).children(rows));
        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 45.0);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(position.get(), 45.0, "scrolling wrote the signal");

        position.set(100.0);
        assert_eq!(
            scrolled(&mut scene, 1),
            100.0,
            "writing the signal scrolled"
        );

        position.set(10_000.0);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(position.get(), 200.0, "cut to where the content ends");
    }

    /// 30-point rows filling the view; the even ones red, the odd ones green.
    fn striped(count: usize) -> Element {
        let stripe = |index: Signal<usize>| {
            row().background(move || {
                if index.get().is_multiple_of(2) {
                    RED
                } else {
                    GREEN
                }
            })
        };
        list(count, 30.0, stripe).fill()
    }

    #[test]
    fn a_reactive_count_grows_from_zero_without_building_offscreen_rows() {
        let count = signal(0_usize);
        let built = Rc::new(Cell::new(0));
        let builds = Rc::clone(&built);
        let root = list(
            move || count.get(),
            30.0,
            move |_| {
                builds.set(builds.get() + 1);
                row().background(RED)
            },
        )
        .fill();
        let mut scene = Scene::new();
        mount(&mut scene, root, 100.0, 100.0, 1.0);
        assert_eq!(built.get(), 0);
        count.set(2);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(built.get(), 2);
        assert!(scene.hit_test(50.0, 75.0).is_none());
        count.set(100_000);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(built.get(), 6, "four visible rows and two for overscan");
        assert_eq!(quad_at(&scene, 50.0, 75.0).1.fill, RED);
    }

    #[test]
    fn a_scroll_request_uses_the_count_from_the_same_batch() {
        let count = signal(2_usize);
        let position = signal(0.0);
        let root = list(move || count.get(), 30.0, |_| row().background(RED))
            .position(position)
            .fill();
        let mut scene = Scene::new();
        mount(&mut scene, root, 100.0, 100.0, 1.0);
        batch(|| {
            position.set(500.0);
            count.set(10);
        });
        assert_eq!(scrolled(&mut scene, 1), 200.0);
        assert_eq!(position.get(), 200.0);
        batch(|| {
            count.set(100);
            position.set(700.0);
        });
        assert_eq!(scrolled(&mut scene, 1), 700.0);
        assert_eq!(position.get(), 700.0);
    }

    #[test]
    fn a_shrinking_list_clamps_its_position_with_gaps() {
        let count = signal(100_000_usize);
        let position = signal(0.0);
        let root = list(
            move || count.get(),
            30.0,
            |index| row().background(move || if index.get() == 3 { GREEN } else { RED }),
        )
        .gap(4.0)
        .position(position)
        .fill();
        let mut scene = Scene::new();
        mount(&mut scene, root, 100.0, 100.0, 1.0);
        position.set(2_000_000.0);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        count.set(4);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(position.get(), 32.0);
        assert_eq!(quad_at(&scene, 50.0, 90.0).1.fill, GREEN);
        count.set(0);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(position.get(), 0.0);
        assert!(scene.hit_test(50.0, 10.0).is_none());
        count.set(1);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(quad_at(&scene, 50.0, 10.0).1.fill, RED);
    }

    #[test]
    fn shrinking_disposes_only_rows_past_the_new_count() {
        let count = signal(4_usize);
        let disposed = Rc::new(Cell::new(0));
        let cleanups = Rc::clone(&disposed);
        let root = list(
            move || count.get(),
            30.0,
            move |_| {
                let cleanups = Rc::clone(&cleanups);
                aratu_reactive::on_cleanup(move || cleanups.set(cleanups.get() + 1));
                row().background(BLUE)
            },
        )
        .fill();
        let mut scene = Scene::new();
        mount(&mut scene, root, 100.0, 100.0, 1.0);
        count.set(2);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(disposed.get(), 2);
        assert_eq!(quad_at(&scene, 50.0, 50.0).1.fill, BLUE);
        assert!(scene.hit_test(50.0, 75.0).is_none());
        count.set(0);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(disposed.get(), 4);
    }

    #[test]
    fn a_list_mounts_only_the_rows_near_its_box() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, striped(1_000));
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        assert_eq!(
            scene.layers()[1].quads.len(),
            6,
            "the four rows in the box and two past its end"
        );
        assert_eq!(
            quad_at(&scene, 50.0, 45.0).0,
            Rect::new(0.0, 30.0, 100.0, 30.0)
        );
        assert!(scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 1.0e9));
        assert_eq!(
            scrolled(&mut scene, 1),
            29_900.0,
            "as far as all the rows go"
        );
    }

    #[test]
    fn list_rows_stay_inside_the_padding_of_the_list() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, striped(1_000).padding(16.0).gap(4.0));
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        assert_eq!(
            quad_at(&scene, 50.0, 20.0).0,
            Rect::new(16.0, 16.0, 68.0, 30.0)
        );
        assert_eq!(
            quad_at(&scene, 50.0, 60.0).0,
            Rect::new(16.0, 50.0, 68.0, 30.0),
            "the gap is between the rows"
        );
    }

    #[test]
    fn rows_that_scroll_out_come_back_showing_what_scrolled_in() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, striped(1_000));
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 300.0);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        let (rect, style) = quad_at(&scene, 50.0, 15.0);
        assert_eq!(rect, Rect::new(0.0, 300.0, 100.0, 30.0), "the eleventh row");
        assert_eq!(style.fill, RED);
        assert_eq!(quad_at(&scene, 50.0, 45.0).1.fill, GREEN);
        let mounted = scene.layers()[1].quads.len();
        assert_eq!(mounted, 8, "two before the box, four in it, two after");

        scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 20_000.0);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(quad_at(&scene, 50.0, 5.0).1.fill, RED, "row 676");
        assert_eq!(quad_at(&scene, 50.0, 15.0).1.fill, GREEN, "row 677");
        assert_eq!(scene.layers()[1].quads.len(), mounted, "the same rows");
    }

    #[test]
    fn a_tap_reaches_the_index_a_row_shows_now() {
        let mut scene = Scene::new();
        let tapped = Rc::new(Cell::new(usize::MAX));
        let rows = {
            let tapped = Rc::clone(&tapped);
            list(1_000, 30.0, move |index| {
                let tapped = Rc::clone(&tapped);
                row()
                    .background(RED)
                    .on_tap(move || tapped.set(index.get()))
            })
        };
        mounting::mount(&mut scene, rows.fill());
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 300.0);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        let node = gestures::tappable_at(&scene, 50.0, 45.0).expect("a row under the point");
        gestures::tap(node);

        assert_eq!(tapped.get(), 11);
    }

    #[test]
    fn rows_stay_exact_twenty_million_points_down() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, striped(1_000_000));
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 20_000_000.0);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        let hit = scene.hit_test(50.0, 15.0).expect("row 666,667");
        let rect = scene[hit.layer].quads.rect(hit.quad).unwrap();
        let [_, offset] = scene[hit.layer].offset();
        assert_eq!(rect.y + offset, 10.0, "it starts 10 points into the box");
        assert!(rect.y.abs() < 70_000.0, "kept near the origin: {}", rect.y);
        assert_eq!(scene[hit.layer].quads.style(hit.quad).unwrap().fill, GREEN);
    }

    /// A 20-point header, a 10-point footer and, between them, whatever `between` mounts.
    fn framed(between: Element) -> Element {
        column()
            .fill()
            .child(row().height(20.0).background(BLUE))
            .child(between)
            .child(row().height(10.0).background(GREEN))
    }

    #[test]
    fn show_mounts_and_unmounts_its_child_with_the_condition() {
        let mut scene = Scene::new();
        let open = signal(false);
        let panel = show(move || open.get(), || row().height(30.0).background(RED));
        mounting::mount(&mut scene, framed(panel));
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(
            quad_at(&scene, 50.0, 25.0).1.fill,
            GREEN,
            "unmounted, it takes no room"
        );

        open.set(true);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(
            quad_at(&scene, 50.0, 25.0),
            (Rect::new(0.0, 20.0, 100.0, 30.0), QuadStyle::fill(RED))
        );
        assert_eq!(
            quad_at(&scene, 50.0, 55.0).1.fill,
            GREEN,
            "the footer made room"
        );

        open.set(false);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(quad_at(&scene, 50.0, 25.0).1.fill, GREEN);
        assert_eq!(
            scene.hit_test(50.0, 55.0),
            None,
            "and nothing is left behind"
        );
    }

    #[test]
    fn what_show_mounts_paints_between_what_is_around_it() {
        let mut scene = Scene::new();
        let open = signal(false);
        let panel = show(move || open.get(), || row().height(30.0).background(RED));
        mounting::mount(&mut scene, framed(panel));
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        open.set(true);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        let depth = |y: f32| {
            let layer = scene.hit_test(50.0, y).unwrap().layer;
            scene.order().iter().position(|id| *id == layer).unwrap()
        };
        assert!(depth(10.0) < depth(30.0), "above the header before it");
        assert!(depth(30.0) < depth(55.0), "below the footer after it");
    }

    #[test]
    fn what_show_unmounts_stops_reacting() {
        let mut scene = Scene::new();
        let open = signal(true);
        let color = signal(RED);
        let runs = Rc::new(Cell::new(0));
        let panel = {
            let runs = Rc::clone(&runs);
            show(
                move || open.get(),
                move || {
                    let runs = Rc::clone(&runs);
                    row().height(30.0).background(move || {
                        runs.set(runs.get() + 1);
                        color.get()
                    })
                },
            )
        };
        mounting::mount(&mut scene, framed(panel));
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        color.set(GREEN);
        assert_eq!(runs.get(), 2);

        open.set(false);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        color.set(BLUE);
        assert_eq!(runs.get(), 2, "its effect was disposed with it");

        open.set(true);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(runs.get(), 3);
        assert_eq!(
            quad_at(&scene, 50.0, 25.0).1.fill,
            BLUE,
            "built again from now"
        );
    }

    #[test]
    fn mounting_again_takes_the_slots_the_last_time_left() {
        let mut scene = Scene::new();
        let open = signal(true);
        let panel = show(
            move || open.get(),
            || {
                column()
                    .background(RED)
                    .child(
                        scroll()
                            .height(40.0)
                            .children((0..5).map(|_| row().height(20.0).background(BLUE))),
                    )
                    .child(list(100, 10.0, |_| row().background(GREEN)).height(30.0))
            },
        );
        mounting::mount(&mut scene, framed(panel));
        placing::flush(&mut scene, 100.0, 200.0, 1.0);
        let layers = scene.layers().len();
        let slots = |scene: &Scene| -> usize {
            scene.layers().iter().map(|layer| layer.quads.slots()).sum()
        };
        let quads = slots(&scene);
        assert_eq!(
            quad_at(&scene, 50.0, 30.0).1.fill,
            BLUE,
            "a row of the scroll"
        );
        assert_eq!(
            quad_at(&scene, 50.0, 65.0).1.fill,
            GREEN,
            "a row of the list"
        );

        for _ in 0..20 {
            open.set(false);
            placing::flush(&mut scene, 100.0, 200.0, 1.0);
            assert_eq!(quad_at(&scene, 50.0, 25.0).1.fill, GREEN, "only the footer");
            open.set(true);
            placing::flush(&mut scene, 100.0, 200.0, 1.0);
        }

        assert_eq!(scene.layers().len(), layers);
        assert_eq!(slots(&scene), quads);
        assert_eq!(quad_at(&scene, 50.0, 30.0).1.fill, BLUE);
        assert_eq!(quad_at(&scene, 50.0, 65.0).1.fill, GREEN);
    }

    /// A row per number, ten points tall for each unit of it.
    fn bars(items: Signal<Vec<u32>>, built: Rc<Cell<u32>>) -> Element {
        column()
            .fill()
            .child(row().height(5.0).background(BLUE))
            .each(
                move || items.get(),
                |item| *item,
                move |item| {
                    built.set(built.get() + 1);
                    row().height(10.0 * item as f32).background(RED)
                },
            )
    }

    #[test]
    fn each_keeps_one_child_per_item_in_the_order_of_the_list() {
        let mut scene = Scene::new();
        let items = signal(vec![1, 2, 3]);
        let built = Rc::new(Cell::new(0));
        mounting::mount(&mut scene, bars(items, Rc::clone(&built)));
        placing::flush(&mut scene, 100.0, 200.0, 1.0);
        let bar = |scene: &Scene, y: f32| quad_at(scene, 50.0, y).0;
        assert_eq!(
            bar(&scene, 2.0),
            Rect::new(0.0, 0.0, 100.0, 5.0),
            "what was there stays first"
        );
        assert_eq!(bar(&scene, 10.0), Rect::new(0.0, 5.0, 100.0, 10.0));
        assert_eq!(bar(&scene, 20.0), Rect::new(0.0, 15.0, 100.0, 20.0));
        assert_eq!(bar(&scene, 40.0), Rect::new(0.0, 35.0, 100.0, 30.0));

        items.set(vec![3, 1]);
        placing::flush(&mut scene, 100.0, 200.0, 1.0);
        assert_eq!(
            bar(&scene, 10.0),
            Rect::new(0.0, 5.0, 100.0, 30.0),
            "3 came first"
        );
        assert_eq!(
            bar(&scene, 40.0),
            Rect::new(0.0, 35.0, 100.0, 10.0),
            "then 1"
        );
        assert_eq!(scene.hit_test(50.0, 50.0), None, "2 left");
        assert_eq!(built.get(), 3, "moving a child does not build it again");

        items.set(vec![3, 4, 1]);
        placing::flush(&mut scene, 100.0, 200.0, 1.0);
        assert_eq!(
            bar(&scene, 40.0),
            Rect::new(0.0, 35.0, 100.0, 40.0),
            "4 in between"
        );
        assert_eq!(bar(&scene, 80.0), Rect::new(0.0, 75.0, 100.0, 10.0));
        assert_eq!(built.get(), 4);
    }

    #[test]
    fn a_node_slot_used_again_keeps_nothing_of_its_last_use() {
        let mut scene = Scene::new();
        let items = signal(Vec::<u32>::new());
        let root = column().fill().each(
            move || items.get(),
            |item| *item,
            |_| {
                row()
                    .height(10.0)
                    .child(row().width(10.0).background(RED))
                    .child(row().width(10.0).background(GREEN))
            },
        );
        mounting::mount(&mut scene, root);
        let show = |scene: &mut Scene, list: Vec<u32>| {
            items.set(list);
            placing::flush(scene, 100.0, 200.0, 1.0);
        };
        show(&mut scene, (0..10).collect());
        show(&mut scene, (0..5).collect());
        show(&mut scene, (20..30).collect());
        show(&mut scene, (25..27).collect());
        assert_eq!(
            quad_at(&scene, 5.0, 15.0).1.fill,
            RED,
            "the second of two rows"
        );
        assert_eq!(quad_at(&scene, 15.0, 15.0).1.fill, GREEN);
        assert_eq!(scene.hit_test(5.0, 25.0), None);

        show(&mut scene, Vec::new());
        assert_eq!(scene.hit_test(5.0, 5.0), None);
        let live: usize = scene.layers().iter().map(|layer| layer.quads.len()).sum();
        assert_eq!(live, 0, "every quad left with its row");
    }

    #[test]
    fn a_child_whose_key_left_stops_reacting_and_frees_its_slots() {
        let mut scene = Scene::new();
        let items = signal(vec![1_u32, 2]);
        let color = signal(RED);
        let runs = Rc::new(Cell::new(0));
        let root = {
            let runs = Rc::clone(&runs);
            column().fill().each(
                move || items.get(),
                |item| *item,
                move |_| {
                    let runs = Rc::clone(&runs);
                    row().height(10.0).background(move || {
                        runs.set(runs.get() + 1);
                        color.get()
                    })
                },
            )
        };
        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 100.0, 200.0, 1.0);
        assert_eq!(runs.get(), 2);

        items.set(vec![2]);
        placing::flush(&mut scene, 100.0, 200.0, 1.0);
        color.set(GREEN);
        assert_eq!(runs.get(), 3, "only the child that stayed ran again");

        let slots = |scene: &Scene| -> usize {
            scene.layers().iter().map(|layer| layer.quads.slots()).sum()
        };
        let before = slots(&scene);
        for round in 0..20_u32 {
            items.set(vec![2, 100 + round]);
            placing::flush(&mut scene, 100.0, 200.0, 1.0);
        }
        assert_eq!(
            slots(&scene),
            before,
            "each new child took the slot the last one left"
        );
    }

    #[test]
    fn an_offset_moves_a_subtree_without_placing_a_node() {
        let mut scene = Scene::new();
        let by = signal([0.0_f32, 0.0]);
        let card = column()
            .size(40.0, 40.0)
            .background(RED)
            .offset(move || by.get())
            .child(row().size(10.0, 10.0).background(GREEN));
        mounting::mount(&mut scene, framed(card));
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(
            quad_at(&scene, 5.0, 25.0).1.fill,
            GREEN,
            "the child, at the card's corner"
        );
        settle(&mut scene);

        by.set([30.0, 12.0]);
        assert_eq!(
            placing::flush(&mut scene, 100.0, 100.0, 1.0),
            0,
            "no node was placed"
        );
        assert_eq!(scene.hit_test(5.0, 25.0), None, "the card left");
        assert_eq!(quad_at(&scene, 35.0, 37.0).1.fill, GREEN, "with its child");
        assert_eq!(quad_at(&scene, 60.0, 50.0).1.fill, RED);
        assert_eq!(
            quad_at(&scene, 50.0, 65.0).1.fill,
            GREEN,
            "the footer after it paints above where they overlap"
        );
    }

    #[test]
    fn an_opacity_fades_the_layers_of_a_subtree_and_of_what_is_in_it() {
        let mut scene = Scene::new();
        let shown = signal(1.0_f32);
        let card = column()
            .size(40.0, 40.0)
            .background(RED)
            .opacity(move || shown.get())
            .child(row().size(10.0, 10.0).background(GREEN).opacity(0.5));
        mounting::mount(&mut scene, framed(card));
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        let fade = |scene: &Scene, x: f32, y: f32| {
            let layer = scene.hit_test(x, y).unwrap().layer;
            scene[layer].opacity()
        };
        assert_eq!(fade(&scene, 30.0, 50.0), 1.0);
        assert_eq!(fade(&scene, 5.0, 25.0), 0.5, "the child has its own");
        settle(&mut scene);

        shown.set(0.5);
        assert_eq!(
            placing::flush(&mut scene, 100.0, 100.0, 1.0),
            0,
            "no node was placed"
        );
        assert_eq!(fade(&scene, 30.0, 50.0), 0.5);
        assert_eq!(
            fade(&scene, 5.0, 25.0),
            0.25,
            "and fades with the card it is in"
        );
        assert_eq!(fade(&scene, 50.0, 10.0), 1.0, "the header is not in it");
    }

    #[test]
    fn what_comes_after_a_scroll_element_paints_above_its_content() {
        let mut scene = Scene::new();
        mounting::mount(&mut scene, framed_list());
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        let layer = |y: f32| scene.hit_test(50.0, y).unwrap().layer.index();
        assert_eq!([layer(10.0), layer(50.0), layer(95.0)], [0, 1, 2]);
    }

    #[test]
    fn children_are_laid_out_inside_their_parent() {
        let mut scene = Scene::new();
        let root = column()
            .fill()
            .padding(10.0)
            .gap(5.0)
            .child(row().height(20.0).background(RED))
            .child(row().height(30.0).background(GREEN));

        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 100.0, 200.0, 1.0);

        assert_eq!(
            quad_at(&scene, 15.0, 15.0).0,
            Rect::new(10.0, 10.0, 80.0, 20.0)
        );
        assert_eq!(
            quad_at(&scene, 15.0, 40.0).0,
            Rect::new(10.0, 35.0, 80.0, 30.0)
        );
        assert_eq!(scene.hit_test(15.0, 32.0), None, "the gap is empty");
    }

    #[test]
    fn each_side_can_have_its_own_padding() {
        let mut scene = Scene::new();
        let insets = Insets {
            top: 10.0,
            right: 20.0,
            bottom: 30.0,
            left: 40.0,
        };
        let root = column()
            .fill()
            .padding_edges(insets)
            .child(row().grow(1.0).background(RED));

        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 100.0, 200.0, 1.0);

        assert_eq!(
            quad_at(&scene, 50.0, 50.0).0,
            Rect::new(40.0, 10.0, 40.0, 160.0)
        );
    }

    #[test]
    fn padding_bound_to_the_safe_area_follows_the_view() {
        let mut scene = Scene::new();
        let root = column()
            .fill()
            .padding_edges(safe_area)
            .child(row().grow(1.0).background(RED));
        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 100.0, 200.0, 1.0);
        assert_eq!(
            quad_at(&scene, 50.0, 100.0).0,
            Rect::new(0.0, 0.0, 100.0, 200.0)
        );

        surroundings::set_safe_area(Insets {
            top: 50.0,
            bottom: 30.0,
            ..Insets::default()
        });
        placing::flush(&mut scene, 100.0, 200.0, 1.0);

        assert_eq!(
            quad_at(&scene, 50.0, 100.0).0,
            Rect::new(0.0, 50.0, 100.0, 120.0)
        );
    }

    #[test]
    fn resizing_the_view_moves_only_what_layout_moves() {
        let mut scene = Scene::new();
        let root = row()
            .fill()
            .child(row().width(40.0).background(RED))
            .child(row().grow(1.0).background(GREEN));
        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 100.0, 50.0, 1.0);
        assert_eq!(
            quad_at(&scene, 50.0, 10.0).0,
            Rect::new(40.0, 0.0, 60.0, 50.0)
        );
        settle(&mut scene);

        placing::flush(&mut scene, 100.0, 50.0, 1.0);
        assert!(!scene.is_dirty(), "same size, nothing to do");

        placing::flush(&mut scene, 140.0, 50.0, 1.0);
        assert_eq!(
            quad_at(&scene, 50.0, 10.0).0,
            Rect::new(40.0, 0.0, 100.0, 50.0)
        );
        assert_eq!(
            quad_at(&scene, 10.0, 10.0).0,
            Rect::new(0.0, 0.0, 40.0, 50.0)
        );
    }

    #[test]
    fn a_reactive_width_lays_out_again_and_moves_what_follows() {
        let width = signal(20.0_f32);
        let mut scene = Scene::new();
        let root = row()
            .fill()
            .child(
                row()
                    .width(move || width.get())
                    .height(10.0)
                    .background(RED),
            )
            .child(row().size(10.0, 10.0).background(GREEN))
            .child(column().child(row().size(10.0, 10.0).background(BLUE)));
        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(quad_at(&scene, 5.0, 5.0).0, Rect::new(0.0, 0.0, 20.0, 10.0));
        assert_eq!(
            quad_at(&scene, 25.0, 5.0).0,
            Rect::new(20.0, 0.0, 10.0, 10.0)
        );

        width.set(50.0);
        let placed = placing::flush(&mut scene, 100.0, 100.0, 1.0);

        assert_eq!(quad_at(&scene, 5.0, 5.0).0, Rect::new(0.0, 0.0, 50.0, 10.0));
        assert_eq!(
            quad_at(&scene, 55.0, 5.0).0,
            Rect::new(50.0, 0.0, 10.0, 10.0)
        );
        assert_eq!(
            quad_at(&scene, 65.0, 5.0).0,
            Rect::new(60.0, 0.0, 10.0, 10.0),
            "a grandchild moves with its parent"
        );
        assert_eq!(placed, 5, "every node moved or is on the path");

        width.set(50.0);
        assert_eq!(placing::flush(&mut scene, 100.0, 100.0, 1.0), 0);
    }

    #[test]
    fn a_sized_element_keeps_its_size_when_its_siblings_overflow() {
        let mut scene = Scene::new();
        let root = column()
            .fill()
            .child(row().height(10.0).background(RED))
            .child(row().height(300.0).background(GREEN))
            .child(row().height(40.0).shrink(1.0).background(BLUE));

        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 100.0, 200.0, 1.0);

        assert_eq!(
            quad_at(&scene, 5.0, 5.0).0,
            Rect::new(0.0, 0.0, 100.0, 10.0)
        );
        assert_eq!(
            quad_at(&scene, 5.0, 150.0).0,
            Rect::new(0.0, 10.0, 100.0, 300.0)
        );
        assert_eq!(
            scene.hit_test(5.0, 315.0),
            None,
            "only what asked to shrink did"
        );
    }

    #[test]
    fn grow_and_padding_follow_their_signals() {
        let share = signal(1.0_f32);
        let inset = signal(0.0_f32);
        let mut scene = Scene::new();
        let root = row()
            .fill()
            .padding(move || inset.get())
            .child(row().grow(move || share.get()).background(RED))
            .child(row().grow(1.0).background(GREEN));
        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 100.0, 40.0, 1.0);
        assert_eq!(quad_at(&scene, 5.0, 5.0).0, Rect::new(0.0, 0.0, 50.0, 40.0));

        share.set(3.0);
        placing::flush(&mut scene, 100.0, 40.0, 1.0);
        assert_eq!(quad_at(&scene, 5.0, 5.0).0, Rect::new(0.0, 0.0, 75.0, 40.0));

        inset.set(10.0);
        placing::flush(&mut scene, 100.0, 40.0, 1.0);
        assert_eq!(
            quad_at(&scene, 15.0, 15.0).0,
            Rect::new(10.0, 10.0, 60.0, 20.0)
        );
    }

    #[test]
    fn edges_land_on_device_pixels() {
        let mut scene = Scene::new();
        let root = row()
            .fill()
            .padding(0.3)
            .child(row().size(10.0, 10.0).background(RED));
        mounting::mount(&mut scene, root);

        placing::flush(&mut scene, 100.0, 100.0, 2.0);
        assert_eq!(
            quad_at(&scene, 5.0, 5.0).0,
            Rect::new(0.5, 0.5, 10.0, 10.0),
            "half a point is one pixel at 2x"
        );

        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(quad_at(&scene, 5.0, 5.0).0, Rect::new(0.0, 0.0, 10.0, 10.0));
    }

    #[test]
    fn a_reactive_background_restyles_its_quad_when_the_signal_changes() {
        let on = signal(false);
        let mut scene = Scene::new();
        let root = row()
            .fill()
            .child(
                row()
                    .size(10.0, 10.0)
                    .background(move || if on.get() { GREEN } else { RED }),
            )
            .child(row().size(10.0, 10.0).background(BLUE));
        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(quad_at(&scene, 5.0, 5.0).1.fill, RED);
        settle(&mut scene);

        on.set(true);
        assert!(!scene.is_dirty(), "the scene changes at flush, not at set");
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        assert_eq!(quad_at(&scene, 5.0, 5.0).1.fill, GREEN);
        assert_eq!(quad_at(&scene, 15.0, 5.0).1.fill, BLUE);
        let mut rects_touched = 0;
        scene.layers_mut()[0]
            .quads
            .flush_rects(|_, _| rects_touched += 1);
        assert_eq!(rects_touched, 0, "a color change moves nothing");
    }

    #[test]
    fn a_tap_reaches_the_nearest_handler_up_the_tree() {
        let taps = Rc::new(Cell::new(0));
        let mut scene = Scene::new();
        let root = row().fill().child(
            row()
                .size(50.0, 50.0)
                .background(RED)
                .on_tap({
                    let taps = taps.clone();
                    move || taps.set(taps.get() + 1)
                })
                .child(row().size(20.0, 20.0).background(BLUE)),
        );
        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        let on_child = gestures::tappable_at(&scene, 5.0, 5.0).expect("the parent handles it");
        gestures::tap(on_child);
        assert_eq!(taps.get(), 1);

        assert_eq!(gestures::tappable_at(&scene, 40.0, 40.0), Some(on_child));
        assert_eq!(gestures::tappable_at(&scene, 80.0, 80.0), None);
    }

    #[test]
    fn an_element_with_no_background_takes_taps_anywhere_in_its_box() {
        let taps = Rc::new(Cell::new(0));
        let mut scene = Scene::new();
        let button = row()
            .size(80.0, 30.0)
            .on_tap({
                let taps = taps.clone();
                move || taps.set(taps.get() + 1)
            })
            .child(text("Send"))
            .child(crate::image(
                aratu_scene::Image::new(1, 1, vec![255; 4]).expect("one texel"),
            ));
        mounting::mount(&mut scene, row().fill().child(button));
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        let node = gestures::tappable_at(&scene, 70.0, 25.0).expect("the empty part of the box");
        gestures::tap(node);

        assert_eq!(taps.get(), 1);
        assert_eq!(
            gestures::tappable_at(&scene, 90.0, 25.0),
            None,
            "outside the box"
        );
    }

    #[test]
    fn a_tap_handler_can_write_the_signal_that_paints_it() {
        let on = signal(false);
        let mut scene = Scene::new();
        let root = row().fill().child(
            row()
                .size(10.0, 10.0)
                .background(move || if on.get() { GREEN } else { RED })
                .on_tap(move || on.update(|value| *value = !*value)),
        );
        mounting::mount(&mut scene, root);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        gestures::tap(gestures::tappable_at(&scene, 5.0, 5.0).unwrap());
        placing::flush(&mut scene, 100.0, 100.0, 1.0);

        assert_eq!(quad_at(&scene, 5.0, 5.0).1.fill, GREEN);
    }
}
