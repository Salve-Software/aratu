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
pub struct Window {
    surface: NativeWindow,
    parent_of_others: Option<NativeWindow>,
}

impl PartialEq for Window {
    fn eq(&self, other: &Self) -> bool {
        self.surface == other.surface
    }
}

impl Eq for Window {}

fn native_window(env: &Env, surface: &JObject) -> Option<NativeWindow> {
    if surface.is_null() {
        return None;
    }
    // SAFETY: the environment is the one of this thread, and Java gives a `Surface`.
    unsafe { NativeWindow::from_surface(env.get_raw().cast(), surface.as_raw()) }
}

impl Window {
    pub(crate) fn from_surfaces(env: &Env, surface: &JObject, parent: &JObject) -> Option<Self> {
        Some(Self {
            surface: native_window(env, surface)?,
            parent_of_others: native_window(env, parent),
        })
    }

    /// Returns the width and the height in pixels.
    pub fn size(&self) -> [u32; 2] {
        [self.surface.width(), self.surface.height()].map(|side| side.max(0).unsigned_abs())
    }

    /// Gives the window a buffer with nothing in it, and leaves it free for others to draw in. One
    /// without a buffer gets no touches, and is not there for a screen reader.
    pub fn show_blank(&self) -> bool {
        let shown = with_activity(|env, activity| {
            let copy = self.copy(env, activity)?;
            let is_shown = native_window(env, &copy).is_some_and(|copy| draw_blank(&copy));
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
            let raw = self.surface.to_surface(env.get_raw().cast());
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

    pub(crate) fn raw_parent_of_others(&self) -> *mut ndk_sys::ANativeWindow {
        let parent = self.parent_of_others.as_ref().unwrap_or(&self.surface);
        parent.ptr().as_ptr()
    }

    /// Asks the display for this many frames a second. With 0 the system chooses.
    pub fn set_frame_rate(&self, rate: f32) {
        let kind = FrameRateCompatibility::Default;
        let _ = self.surface.set_frame_rate(rate, kind);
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
        self.surface.window_handle()
    }
}

impl HasDisplayHandle for Window {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::android())
    }
}
