use jni::objects::{JObject, JValue};
use jni::{Env, jni_sig, jni_str};
use ndk::hardware_buffer_format::HardwareBufferFormat;
use ndk::native_window::{FrameRateCompatibility, NativeWindow};
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

use crate::activity::{load_class, with_activity};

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

    /// Gives the window a buffer with nothing in it, and leaves it free for others to draw in. One
    /// without a buffer gets no touches, and is not there for a screen reader.
    pub fn show_blank(&self) -> bool {
        let shown = with_activity(|env, activity| {
            let copy = self.copy(env, activity)?;
            // SAFETY: the environment is the one of this thread, and `copy` is a `Surface`.
            let window = unsafe { NativeWindow::from_surface(env.get_raw().cast(), copy.as_raw()) };
            let is_shown = window.is_some_and(|window| draw_blank(&window));
            env.call_method(&copy, jni_str!("release"), jni_sig!("()V"), &[])?;
            Ok(is_shown)
        });
        shown.unwrap_or(false)
    }

    // The processor and Vulkan cannot draw through the same handle, not even one after the other.
    fn copy<'local>(
        &self,
        env: &mut Env<'local>,
        activity: &JObject,
    ) -> jni::errors::Result<JObject<'local>> {
        // SAFETY: the environment is the one of this thread, and gets a new local reference.
        let surface = unsafe {
            let raw = self.0.to_surface(env.get_raw().cast());
            JObject::from_raw(env, raw)
        };
        let class = load_class(env, activity, jni_str!("dev.aratu.SurfaceCopy"))?;
        env.call_static_method(
            class,
            jni_str!("of"),
            jni_sig!("(Landroid/view/Surface;)Landroid/view/Surface;"),
            &[JValue::Object(&surface)],
        )?
        .l()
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

// The surfaces over a window take the scale of its buffer, so it cannot be smaller. This format has
// half of the bytes, and the memory comes with zeros.
fn draw_blank(window: &NativeWindow) -> bool {
    let format = HardwareBufferFormat::R5G6B5_UNORM;
    let is_set = window.set_buffers_geometry(0, 0, Some(format)).is_ok();
    is_set && window.lock(None).is_ok()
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
