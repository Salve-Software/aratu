use ndk::native_window::NativeWindow;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

/// The surface of an activity's window, for as long as the system keeps it.
#[derive(Clone, Debug)]
pub struct Window(NativeWindow);

impl Window {
    /// The window of `app`, between the events that open and close it.
    pub fn of(app: &android_activity::AndroidApp) -> Option<Self> {
        app.native_window().map(Self)
    }

    /// Width and height in pixels.
    pub fn size(&self) -> [u32; 2] {
        [self.0.width(), self.0.height()].map(|side| side.max(0).unsigned_abs())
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
