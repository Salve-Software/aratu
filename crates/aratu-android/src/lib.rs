//! The Android host: the activity's window, its vsync, and what only its Java side hears.
#![cfg(target_os = "android")]
#![expect(unsafe_code, reason = "the NDK and JNI are C")]

mod bridge;
mod choreographer;
mod commit;
pub mod fonts;
mod heard;
pub mod images;
mod native_views;
mod natives;
pub mod net;
pub mod trace;
mod window;

pub use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent, input};
pub use bridge::{Bridge, Item};
pub use choreographer::Choreographer;
pub use commit::after_commit;
pub use heard::{Edit, Event, Way};
pub use native_views::{
    Finger, NativeView, NativeViewPlacement, Touch, TouchOpening, ViewHandle, on_view_thread,
};
pub use ndk::looper::{ForeignLooper, Poll, ThreadLooper};
pub use window::Window;

/// Has a function run on the main thread as a process starts for an activity, ahead of it.
#[macro_export]
macro_rules! on_launch {
    ($ready:path) => {
        #[unsafe(no_mangle)]
        extern "system" fn Java_dev_aratu_AratuApplication_launched(
            _: *mut core::ffi::c_void,
            _: *mut core::ffi::c_void,
        ) {
            $ready();
        }
    };
}

/// Whether the system shows things dark, by the night of its configuration.
pub fn is_dark(app: &AndroidApp) -> bool {
    app.config().ui_mode_night() == ndk::configuration::UiModeNight::Yes
}

/// Has the system keep `state` for the activity, to give back if it ends the process.
pub fn keep_state(saver: &android_activity::StateSaver<'_>, state: &[u8]) {
    // SAFETY: android-activity 0.6.2 asks for bytes that live as long as the event, yet
    // `StateSaver::store` copies them into the glue's own buffer before it returns
    // (`NativeActivityGlue::set_saved_state`), so nothing holds them after this call.
    let state = unsafe { std::slice::from_raw_parts(state.as_ptr(), state.len()) };
    saver.store(state);
}
