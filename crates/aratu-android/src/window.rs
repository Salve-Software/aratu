use ndk::native_window::{FrameRateCompatibility, NativeWindow};
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

/// The surface of the window of an activity.
#[derive(Clone, Debug)]
pub struct Window(NativeWindow);

impl Window {
    /// Returns the window of `app`, if it is open.
    pub fn of(app: &android_activity::AndroidApp) -> Option<Self> {
        app.native_window().map(Self)
    }

    /// Returns the width and the height in pixels.
    pub fn size(&self) -> [u32; 2] {
        [self.0.width(), self.0.height()].map(|side| side.max(0).unsigned_abs())
    }

    pub(crate) fn raw(&self) -> *mut ndk_sys::ANativeWindow {
        self.0.ptr().as_ptr()
    }

    /// Asks the display for this many frames a second. With 0 the system chooses.
    pub fn set_frame_rate(&self, rate: f32) {
        let kind = FrameRateCompatibility::Default;
        let _ = self.0.set_frame_rate(rate, kind);
    }
}

impl HasWindowHandle for Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.0.window_handle()
    }
}

impl HasDisplayHandle for Window {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::android())
    }
}
