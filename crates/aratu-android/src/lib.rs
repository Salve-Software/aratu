//! The Android platform: the activity, its window and vsync, and the services of the system.
#![cfg(target_os = "android")]
#![expect(unsafe_code, reason = "the NDK and JNI are C")]

mod access;
mod activity;
mod breaks;
mod bridge;
mod buffers;
mod choreographer;
mod events;
pub mod fonts;
pub mod images;
mod input;
pub mod locale;
mod memory;
mod native_views;
mod natives;
pub mod net;
mod permissions;
mod surfaces;
mod system_functions;
pub mod trace;
mod window;

pub use access::{AccessItem, AccessRole};
pub use activity::{callback, load_class, perform_haptic, run_on_main_thread, with_activity};
pub use android_activity::{AndroidApp, MainEvent, PollEvent};
pub use bridge::Bridge;
pub use buffers::{LockedPixels, SharedBuffer};
pub use choreographer::{Choreographer, Deadlines, Refresh, Timeline, instant};
pub use events::{AccessAction, EditorState, Event, KeyboardMotion};
pub use input::{InputEvent, KeyPress, Keycode, Touch, TouchAction, TouchPointer, Wheel};
pub use memory::release_unused_memory;
pub use native_views::{
    NativeView, NativeViewPlacement, NativeViewSurroundings, ReturnedTouch, TouchPhase, ViewHandle,
};
pub use ndk::looper::{ForeignLooper, Poll, ThreadLooper};
pub use permissions::{PermissionState, open_settings, permission_state, request_permissions};
pub use surfaces::{SurfaceControl, SurfaceTransaction, after_commit};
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

/// Returns whether the system is in dark mode.
pub fn is_dark(app: &AndroidApp) -> bool {
    app.config().ui_mode_night() == ndk::configuration::UiModeNight::Yes
}

/// Saves the state that the activity gets back if the system ends the process.
pub fn save_state(saver: &android_activity::StateSaver<'_>, state: &[u8]) {
    // SAFETY: android-activity 0.6.2 copies the bytes before `store` returns, although it asks for
    // a longer lifetime.
    let state = unsafe { std::slice::from_raw_parts(state.as_ptr(), state.len()) };
    saver.store(state);
}
