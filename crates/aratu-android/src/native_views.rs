//! Views of the system shown under the window, each through a hole in the drawing.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use jni::objects::{JObject, JValue};
use jni::refs::Global;
use jni::sys::jint;
use jni::{Env, jni_sig, jni_str};

use crate::activity::{Task, run_on_main_thread, with_delegate};

type Factory =
    Box<dyn for<'a> FnOnce(&mut Env<'a>, &JObject<'a>) -> jni::errors::Result<JObject<'a>> + Send>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct HandleState {
    view: Option<Global<JObject<'static>>>,
    pending: Vec<Task>,
}

/// A reference to a native view that other threads can use, even before the view exists.
#[derive(Clone, Default)]
pub struct ViewHandle(Arc<Mutex<HandleState>>);

impl std::fmt::Debug for ViewHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ViewHandle")
    }
}

impl ViewHandle {
    /// Runs `task` with the view on the main thread, in order, once the view exists.
    pub fn run(
        &self,
        task: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send + 'static,
    ) {
        let mut state = lock(&self.0);
        state.pending.push(Box::new(task));
        if state.view.is_some() {
            let handle = self.clone();
            run_on_main_thread(move |env, _| handle.run_pending(env));
        }
    }

    fn run_pending(&self, env: &mut Env) -> jni::errors::Result<()> {
        let mut state = lock(&self.0);
        let Some(view) = &state.view else {
            return Ok(());
        };
        let view = env.new_local_ref(view)?;
        let pending = std::mem::take(&mut state.pending);
        drop(state);
        pending.into_iter().try_for_each(|task| task(env, &view))
    }
}

/// An `android.view.View`, created when its element is mounted.
#[derive(Default)]
pub struct NativeView {
    factory: Option<Factory>,
    handle: ViewHandle,
}

impl std::fmt::Debug for NativeView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NativeView")
    }
}

impl NativeView {
    /// `factory` creates the view for an activity. It runs on the main thread, and not on the
    /// thread of the app.
    pub fn new(
        factory: impl for<'a> FnOnce(&mut Env<'a>, &JObject<'a>) -> jni::errors::Result<JObject<'a>>
        + Send
        + 'static,
    ) -> Self {
        Self {
            factory: Some(Box::new(factory)),
            handle: ViewHandle::default(),
        }
    }

    pub fn handle(&self) -> ViewHandle {
        self.handle.clone()
    }

    /// Does nothing: the creation runs on another thread, where `_around` has no effect.
    pub fn within(self, _around: impl FnOnce(&mut dyn FnMut()) + 'static) -> Self {
        self
    }

    pub(crate) fn mount(self, number: u32, serial: i64, color_under: i32) {
        let Self { factory, handle } = self;
        let Some(factory) = factory else { return };
        run_on_main_thread(move |env, activity| {
            let activity = env.new_local_ref(activity)?;
            let view = factory(env, &activity)?;
            lock(&handle.0).view = Some(env.new_global_ref(&view)?);
            handle.run_pending(env)?;
            with_delegate(|env, delegate| {
                env.call_method(
                    delegate,
                    jni_str!("addNativeView"),
                    jni_sig!("(IJLandroid/view/View;I)V"),
                    &[
                        JValue::Int(number as i32),
                        JValue::Long(serial),
                        JValue::Object(&view),
                        JValue::Int(color_under),
                    ],
                )?;
                Ok(())
            });
            Ok(())
        });
    }
}

/// The size of a native view, its visible part and where that goes in the window, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeViewPlacement {
    pub number: u32,
    pub size: [i32; 2],
    pub source_crop: [i32; 4],
    pub dest_frame: [i32; 4],
}

impl NativeViewPlacement {
    pub(crate) fn numbers(&self) -> impl Iterator<Item = jint> + use<> {
        std::iter::once(self.number as jint)
            .chain(self.size)
            .chain(self.source_crop)
            .chain(self.dest_frame)
    }
}

/// What is around a native view that is at rest, in pixels of the window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NativeViewSurroundings {
    pub view: u32,
    pub color_under: i32,
    /// Whether the app takes a drag to the left, to the right, up and down.
    pub app_drags: [bool; 4],
    /// Touches here go straight to the view, except in the excluded rectangles.
    pub touch_area: [i32; 4],
    pub excluded: Vec<[i32; 4]>,
}

impl NativeViewSurroundings {
    pub(crate) fn numbers(&self) -> impl Iterator<Item = jint> {
        let bits = self.app_drags.iter().enumerate();
        let app_drags = bits.map(|(at, is_taken)| jint::from(*is_taken) << at).sum();
        let count = self.excluded.len() as jint;
        [self.view as jint, self.color_under, app_drags, count]
            .into_iter()
            .chain(self.touch_area)
            .chain(self.excluded.iter().copied().flatten())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Down,
    Move,
    Up,
    Cancel,
}

/// A touch that a native view did not take, in pixels of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReturnedTouch {
    pub phase: TouchPhase,
    pub finger: u32,
    pub at: [f32; 2],
    pub time: Instant,
}

/// A `MotionEvent` over a native view, in pixels of the window and nanoseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Touch {
    pub down_time: i64,
    pub event_time: i64,
    pub action: i32,
    pub pointers: Vec<TouchPointer>,
    pub device: i32,
    pub source: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchPointer {
    pub id: i32,
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub size: f32,
}
