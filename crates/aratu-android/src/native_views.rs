//! Views of the app's under the window, each seen through a hole in what is drawn there.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jni::objects::{JObject, JValue};
use jni::refs::Global;
use jni::sys::jlong;
use jni::{Env, JavaVM, jni_sig, jni_str};

/// What runs on the thread of the views, with the activity there is.
type Task = Box<dyn FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send>;

/// The activity that is connected, for what is asked of it by who knows none.
static ACTIVITY: Mutex<Option<(JavaVM, Global<JObject<'static>>)>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn connect(env: &mut Env, vm: &JavaVM, activity: &JObject) -> jni::errors::Result<()> {
    let activity = env.new_global_ref(activity)?;
    *lock(&ACTIVITY) = Some((vm.clone(), activity));
    Ok(())
}

/// Runs `task` on the thread of the system's views, with the activity, once that is free. What it
/// fails with is thrown there, which ends the app as what any view throws does.
pub fn on_view_thread(
    task: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send + 'static,
) {
    let connected = lock(&ACTIVITY);
    let Some((vm, activity)) = &*connected else {
        return;
    };
    let task: Box<Task> = Box::new(Box::new(task));
    let task = Box::into_raw(task).expose_provenance() as jlong;
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        let task = [JValue::Long(task)];
        env.call_method(activity, jni_str!("post"), jni_sig!("(J)V"), &task)?;
        Ok(())
    });
}

/// Runs what `on_view_thread` was given, which the activity passes once.
pub(crate) fn run(env: &mut Env, activity: &JObject, task: jlong) -> jni::errors::Result<()> {
    let task = std::ptr::with_exposed_provenance_mut::<Task>(task as usize);
    // SAFETY: the number is that of the box `on_view_thread` leaked for this call, the only one.
    let task = unsafe { Box::from_raw(task) };
    task(env, activity)
}

/// What makes a view, for the activity given.
type Make =
    Box<dyn for<'a> FnOnce(&mut Env<'a>, &JObject<'a>) -> jni::errors::Result<JObject<'a>> + Send>;

/// A view once it is made, and what was asked of it before that.
#[derive(Default)]
struct Held {
    view: Option<Global<JObject<'static>>>,
    waiting: Vec<Task>,
}

/// A view, made or yet to be, for who has things to ask of it from another thread.
#[derive(Clone, Default)]
pub struct ViewHandle(Arc<Mutex<Held>>);

impl std::fmt::Debug for ViewHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ViewHandle")
    }
}

impl ViewHandle {
    /// Runs `task` with the view, on the thread of the system's views, once there is one, and after
    /// all that was asked of it before.
    pub fn run(
        &self,
        task: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send + 'static,
    ) {
        let mut held = lock(&self.0);
        held.waiting.push(Box::new(task));
        if held.view.is_some() {
            let handle = self.clone();
            on_view_thread(move |env, _| handle.catch_up(env));
        }
    }

    fn catch_up(&self, env: &mut Env) -> jni::errors::Result<()> {
        let mut held = lock(&self.0);
        let Some(view) = &held.view else {
            return Ok(());
        };
        let view = env.new_local_ref(view)?;
        let waiting = std::mem::take(&mut held.waiting);
        drop(held);
        waiting.into_iter().try_for_each(|task| task(env, &view))
    }
}

/// An `android.view.View` that an app brings, made once what it is for shows; by default, nothing.
#[derive(Default)]
pub struct NativeView {
    make: Option<Make>,
    handle: ViewHandle,
}

impl std::fmt::Debug for NativeView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NativeView")
    }
}

impl NativeView {
    /// `make` gives an `android.view.View` for the activity it is passed. It runs on the thread of
    /// the system's views, which is not the one of the app.
    pub fn new(
        make: impl for<'a> FnOnce(&mut Env<'a>, &JObject<'a>) -> jni::errors::Result<JObject<'a>>
        + Send
        + 'static,
    ) -> Self {
        Self {
            make: Some(Box::new(make)),
            handle: ViewHandle::default(),
        }
    }

    /// The view for who has things to ask of it.
    pub fn handle(&self) -> ViewHandle {
        self.handle.clone()
    }

    /// What makes the view runs on a thread where nothing can be around it.
    pub fn within(self, _around: impl FnOnce(&mut dyn FnMut()) + 'static) -> Self {
        self
    }

    /// Makes the view the native view of a number, on the thread of the views.
    pub(crate) fn bring(self, number: u32, serial: i64) {
        let Self { make, handle } = self;
        let Some(make) = make else { return };
        on_view_thread(move |env, activity| {
            let activity = env.new_local_ref(activity)?;
            let view = make(env, &activity)?;
            lock(&handle.0).view = Some(env.new_global_ref(&view)?);
            handle.catch_up(env)?;
            env.call_method(
                &activity,
                jni_str!("addNativeView"),
                jni_sig!("(IJLandroid/view/View;)V"),
                &[
                    JValue::Int(number as i32),
                    JValue::Long(serial),
                    JValue::Object(&view),
                ],
            )?;
            Ok(())
        });
    }
}

/// Where a native view is in a frame: its size, what of it shows, as its sides, and where that goes, all
/// in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeViewPlacement {
    pub number: u32,
    pub size: [i32; 2],
    pub source_crop: [i32; 4],
    pub dest_frame: [i32; 4],
}

/// A part of the window that is left to a native view, by its sides in pixels, without some in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TouchOpening {
    pub rect: [i32; 4],
    pub excluded: Vec<[i32; 4]>,
}

/// What a finger does on a native view, in pixels of the window; the times are in nanoseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Touch {
    pub began: i64,
    pub now: i64,
    pub action: i32,
    pub fingers: Vec<Finger>,
    pub device: i32,
    pub source: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finger {
    pub id: i32,
    pub at: [f32; 2],
    pub pressure: f32,
    pub size: f32,
}
