//! Drives an app as a window does, for tests of what it asks of the shell. Nothing is drawn.

use std::time::Instant;

use aratu_render::{ChangeTracker, FrameStart, SceneChanges, SyncStats, Viewport, WindowRenderer};
use aratu_scene::{Rgba, Scene};

use crate::session::{FrameOutcome, Session};
use crate::{
    Access, AccessAction, App, Config, Input, Pointer, Preferences, TracePoint, View, Waker,
};

#[derive(Default)]
struct Unseen {
    tracker: ChangeTracker,
    changes: SceneChanges,
}

impl WindowRenderer for Unseen {
    fn resize(&mut self, _: u32, _: u32) {}

    fn size(&self) -> (u32, u32) {
        (0, 0)
    }

    fn begin_frame(&mut self) -> FrameStart {
        FrameStart::Ready
    }

    fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats {
        let (width, height) = self.size();
        let viewport = Viewport {
            width,
            height,
            scale,
        };
        self.changes = SceneChanges::default();
        let changes = &mut self.changes;
        (self.tracker).collect(scene, viewport, Instant::now(), changes)
    }

    fn render(&mut self, _: Rgba) -> u32 {
        0
    }

    fn present(&mut self) {}
}

/// An app that gets its events and its frames from a test.
pub struct Driver<A> {
    session: Session<A>,
    view: View,
    renderer: Unseen,
}

impl<A: App> Driver<A> {
    /// Starts an app in a view.
    pub fn new(app: A, view: View, waker: Waker) -> Self {
        let mut session = Session::new(Config::default(), app, waker);
        session.start(view);
        Self {
            session,
            view,
            renderer: Unseen::default(),
        }
    }

    /// Returns whether the app needs a frame after it.
    pub fn input(&mut self, input: Input) -> bool {
        self.session.input(self.view, input, Instant::now())
    }

    /// Moves a finger that is followed closely. Returns whether the app needs a frame after it.
    pub fn trace(&mut self, pointer: Pointer, points: &[TracePoint]) -> bool {
        self.session.trace(self.view, pointer, points)
    }

    /// Sets something for all apps, as the user does in the settings of a phone.
    pub fn set_preferences(&mut self, now: Preferences) {
        self.session.set_preferences(now);
        self.input(Input::Resize);
    }

    /// Sets when the next frame will be on the screen.
    pub fn set_seen_at(&mut self, seen: Option<Instant>) {
        self.session.set_seen_at(seen);
    }

    /// Returns whether the app needs another one after it.
    pub fn frame(&mut self) -> bool {
        let renderer = &mut self.renderer;
        let outcome = self.session.frame(renderer, self.view, &mut |_| {});
        matches!(outcome, FrameOutcome::Drawn { more: true })
    }

    /// Begins the turns of the app on this thread, or ends them for another one to have some.
    #[cfg(feature = "hosted")]
    pub fn set_current(&mut self, is_current: bool) {
        self.session.set_current(is_current);
    }

    /// Returns whether a drag from a point moves something in the app.
    #[cfg(feature = "hosted")]
    pub fn takes_drag(&mut self, at: [f32; 2], travel: [f32; 2]) -> bool {
        self.session.takes_drag(at, travel)
    }

    /// Returns the accessibility elements in reading order.
    pub fn access(&mut self) -> Vec<Access> {
        self.session.access()
    }

    /// Does what a screen reader asks for. Returns whether the app needs a frame after it.
    pub fn perform_access_action(&mut self, id: u64, action: AccessAction) -> bool {
        self.session.perform_access_action(self.view, id, action)
    }

    /// Ends the app, as a phone does with its activity.
    pub fn end(mut self) {
        self.session.end();
    }

    /// Returns when the app asked to be called, if nothing happens before.
    pub fn take_next_call(&mut self) -> Option<Instant> {
        self.session.take_frame_at()
    }
}
