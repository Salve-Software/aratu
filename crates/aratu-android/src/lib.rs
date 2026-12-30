//! The Android platform: the activity, its window and vsync, and the services of the system.
#![cfg(target_os = "android")]
#![expect(unsafe_code, reason = "the NDK and JNI are C")]

mod access;
mod activity;
pub mod around;
mod breaks;
mod bridge;
mod buffers;
mod choreographer;
pub mod clipboard;
mod context;
mod events;
pub mod fonts;
pub mod images;
mod inbox;
mod input;
pub mod locale;
mod memory;
mod native_views;
mod natives;
pub mod net;
mod output;
mod permissions;
mod surfaces;
mod system_functions;
mod texts;
mod threads;
pub mod trace;
mod turns;
mod wakes;
mod window;

pub use access::{AccessItem, AccessRole};
pub use activity::{
    NativeClass, announce, callback, is_explored_by_touch, kept_ask, load_class, perform_haptic,
    run_on_main_thread, set_bar_icons, set_bars_hidden, with_activity,
};
pub use bridge::Bridge;
pub use buffers::{LockedPixels, SharedBuffer};
pub use choreographer::{Choreographer, Deadlines, Refresh, Timeline, instant};
pub use context::{
    class_of_app, entry, prepare_process, sdk_version, set_entry, with_class, with_context,
};
pub use events::{
    AccessAction, ActivityEvent, BackEvent, EditorState, Event, FillableField, KeyboardMotion,
    WindowEvent,
};
pub use inbox::Configuration;
pub use input::{InputEvent, KeyPress, Keycode, Touch, TouchAction, TouchPointer, Wheel};
pub use memory::release_unused_memory;
pub use native_views::{
    NativeView, NativeViewPlacement, NativeViewSurroundings, ReturnedTouch, TouchPhase, ViewHandle,
};
#[doc(hidden)]
pub use natives::run_app;
pub use ndk::looper::{ForeignLooper, Poll, ThreadLooper};
pub use permissions::{PermissionState, open_settings, permission_state, request_permissions};
pub use surfaces::{SurfaceControl, SurfaceTransaction, after_commit};
pub use texts::{text_array, text_of};
pub use threads::{ThreadRole, start_only_threads_that_work};
pub use turns::{Guest, NextTurn};
pub use window::Window;

/// Runs a function on the main thread as soon as the process starts, before the activity, with the
/// size of the display in pixels.
#[macro_export]
macro_rules! on_launch {
    ($function:path) => {
        #[unsafe(no_mangle)]
        extern "system" fn Java_dev_aratu_AratuApplication_launched(
            _: *mut core::ffi::c_void,
            _: *mut core::ffi::c_void,
            width: i32,
            height: i32,
        ) {
            $function([width, height].map(i32::unsigned_abs));
        }
    };
}

/// Defines the function that runs the app of an activity, on a thread with a looper.
#[macro_export]
macro_rules! on_run {
    ($function:expr) => {
        #[allow(unsafe_code, reason = "Java finds the function by its exported name")]
        #[unsafe(no_mangle)]
        extern "system" fn Java_dev_aratu_Native_run(
            env: *mut core::ffi::c_void,
            app: *mut core::ffi::c_void,
        ) {
            // SAFETY: Java calls this method of `Native`, with these pointers.
            unsafe { $crate::run_app(env, app, $function) };
        }

        #[allow(unsafe_code, reason = "Java finds the function by its exported name")]
        #[unsafe(no_mangle)]
        extern "system" fn Java_dev_aratu_AppManifest_libraryLoaded(
            _: *mut core::ffi::c_void,
            _: *mut core::ffi::c_void,
        ) {
            $crate::set_entry($function);
        }
    };
}
