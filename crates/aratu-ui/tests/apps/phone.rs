//! A phone that has several apps on one thread, as the screens that another app shows.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use aratu_shell::driver::Driver;
use aratu_shell::{App, Appearance, Input, Insets, Pointer, View, Waker};
use aratu_ui::{Config, Element, open_app, run};

pub(crate) const VIEW: View = View {
    width: 200.0,
    height: 300.0,
    scale: 2.0,
    safe_area: Insets::all(0.0),
    bottom_bar: 0.0,
    appearance: Appearance::Light,
    text_scale: 1.0,
    drawn_ahead: [0.0, 0.0],
};

pub(crate) const MIDDLE: [f32; 2] = [100.0, 150.0];

trait AnyApp {
    fn set_current(&mut self, is_current: bool);
    fn input(&mut self, input: Input);
    fn frame(&mut self) -> bool;
    fn labels(&mut self) -> Vec<String>;
    fn takes_drag(&mut self, travel: [f32; 2]) -> bool;
    fn end(self: Box<Self>);
}

impl<A: App> AnyApp for Driver<A> {
    fn set_current(&mut self, is_current: bool) {
        Self::set_current(self, is_current);
    }

    fn input(&mut self, input: Input) {
        Self::input(self, input);
    }

    fn frame(&mut self) -> bool {
        Self::frame(self)
    }

    fn labels(&mut self) -> Vec<String> {
        let elements = self.access().into_iter();
        elements.map(|element| element.label).collect()
    }

    fn takes_drag(&mut self, travel: [f32; 2]) -> bool {
        Self::takes_drag(self, MIDDLE, travel)
    }

    fn end(self: Box<Self>) {
        (*self).end();
    }
}

struct Screen {
    app: Box<dyn AnyApp>,
    wakes: Arc<AtomicUsize>,
}

#[derive(Default)]
pub(crate) struct Phone {
    screens: Vec<Option<Screen>>,
    current: Option<usize>,
}

impl Phone {
    pub(crate) fn open(&mut self, root: impl FnOnce() -> Element + 'static) -> usize {
        self.open_in(VIEW, Config::default(), root)
    }

    pub(crate) fn open_in(
        &mut self,
        view: View,
        config: Config,
        root: impl FnOnce() -> Element + 'static,
    ) -> usize {
        self.leave_current();
        let wakes = Arc::new(AtomicUsize::new(0));
        let waker = {
            let wakes = Arc::clone(&wakes);
            Waker::new(move || {
                wakes.fetch_add(1, Ordering::Relaxed);
            })
        };
        let opened = open_app(|| run(config, root), waker.clone());
        let (_, app) = opened.unwrap_or_else(|error| panic!("{error}"));
        let app = Box::new(Driver::new(app, view, waker));
        self.screens.push(Some(Screen { app, wakes }));
        let at = self.screens.len() - 1;
        self.current = Some(at);
        self.input(at, Input::Woken);
        self.times_woken(at);
        at
    }

    fn app(&mut self, at: usize) -> &mut dyn AnyApp {
        let screen = self.screens[at].as_mut();
        &mut *screen.expect("an open screen").app
    }

    fn leave_current(&mut self) {
        if let Some(at) = self.current.take() {
            self.app(at).set_current(false);
        }
    }

    pub(crate) fn turn(&mut self, at: usize) {
        if self.current != Some(at) {
            self.leave_current();
            self.app(at).set_current(true);
            self.current = Some(at);
        }
    }

    pub(crate) fn draw(&mut self, at: usize) {
        self.turn(at);
        while self.app(at).frame() {}
    }

    pub(crate) fn input_only(&mut self, at: usize, input: Input) {
        self.turn(at);
        self.app(at).input(input);
    }

    pub(crate) fn input(&mut self, at: usize, input: Input) {
        self.input_only(at, input);
        self.draw(at);
    }

    pub(crate) fn tap_at(&mut self, at: usize, [x, y]: [f32; 2]) {
        let pointer = Pointer::Touch(0);
        self.input(at, Input::Down { x, y, pointer });
        self.input(at, Input::Up { x, y, pointer });
    }

    pub(crate) fn tap(&mut self, at: usize) {
        self.tap_at(at, MIDDLE);
    }

    pub(crate) fn read(&mut self, at: usize) -> Vec<String> {
        self.turn(at);
        self.app(at).labels()
    }

    pub(crate) fn takes_drag(&mut self, at: usize, travel: [f32; 2]) -> bool {
        self.turn(at);
        self.app(at).takes_drag(travel)
    }

    pub(crate) fn times_woken(&self, at: usize) -> usize {
        let screen = self.screens[at].as_ref().expect("an open screen");
        screen.wakes.swap(0, Ordering::Relaxed)
    }

    pub(crate) fn close(&mut self, at: usize) {
        self.turn(at);
        self.current = None;
        let screen = self.screens[at].take();
        screen.expect("an open screen").app.end();
    }
}
