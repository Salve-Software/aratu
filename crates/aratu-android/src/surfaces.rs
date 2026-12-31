//! Surfaces that the system's compositor puts together, and changes to many of them at once.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::io;
use std::os::fd::{FromRawFd, OwnedFd};
use std::ptr::NonNull;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use aratu_scene::Rgba;
use jni::sys::{JNIEnv, jobject};
use jni::{jni_sig, jni_str};
use ndk_sys::{ADataSpace, AHardwareBuffer, ANativeWindow, ARect};

use crate::Window;
use crate::activity::attached;
use crate::buffers::{Memory, SharedBuffer};
use crate::system_functions::find_function;

#[repr(C)]
struct RawControl([u8; 0]);
#[repr(C)]
struct RawTransaction([u8; 0]);
#[repr(C)]
struct RawStats([u8; 0]);

type Callback = unsafe extern "C" fn(*mut c_void, *mut RawStats);
type SetCallback = unsafe extern "C" fn(*mut RawTransaction, *mut c_void, Callback);
type SetPosition = unsafe extern "C" fn(*mut RawTransaction, *mut RawControl, i32, i32);
type SetScale = unsafe extern "C" fn(*mut RawTransaction, *mut RawControl, f32, f32);
type SetCrop = unsafe extern "C" fn(*mut RawTransaction, *mut RawControl, *const ARect);
type SetTimeline = unsafe extern "C" fn(*mut RawTransaction, i64);
type FromJava = unsafe extern "C" fn(*mut JNIEnv, jobject) -> *mut RawControl;

unsafe extern "C" {
    fn ASurfaceControl_createFromWindow(
        window: *mut ANativeWindow,
        name: *const c_char,
    ) -> *mut RawControl;
    fn ASurfaceControl_create(parent: *mut RawControl, name: *const c_char) -> *mut RawControl;
    fn ASurfaceControl_release(control: *mut RawControl);
    fn ASurfaceTransaction_create() -> *mut RawTransaction;
    fn ASurfaceTransaction_delete(transaction: *mut RawTransaction);
    fn ASurfaceTransaction_apply(transaction: *mut RawTransaction);
    fn ASurfaceTransaction_setOnComplete(
        transaction: *mut RawTransaction,
        context: *mut c_void,
        callback: Callback,
    );
    fn ASurfaceTransaction_reparent(
        transaction: *mut RawTransaction,
        control: *mut RawControl,
        parent: *mut RawControl,
    );
    fn ASurfaceTransaction_setVisibility(
        transaction: *mut RawTransaction,
        control: *mut RawControl,
        visibility: i8,
    );
    fn ASurfaceTransaction_setZOrder(
        transaction: *mut RawTransaction,
        control: *mut RawControl,
        order: i32,
    );
    fn ASurfaceTransaction_setBuffer(
        transaction: *mut RawTransaction,
        control: *mut RawControl,
        buffer: *mut AHardwareBuffer,
        fence: c_int,
    );
    fn ASurfaceTransaction_setBufferTransparency(
        transaction: *mut RawTransaction,
        control: *mut RawControl,
        transparency: i8,
    );
    fn ASurfaceTransaction_setBufferAlpha(
        transaction: *mut RawTransaction,
        control: *mut RawControl,
        alpha: f32,
    );
    fn ASurfaceTransaction_setColor(
        transaction: *mut RawTransaction,
        control: *mut RawControl,
        r: f32,
        g: f32,
        b: f32,
        alpha: f32,
        space: ADataSpace,
    );
    fn ASurfaceTransactionStats_getASurfaceControls(
        stats: *mut RawStats,
        controls: *mut *mut *mut RawControl,
        count: *mut usize,
    );
    fn ASurfaceTransactionStats_releaseASurfaceControls(controls: *mut *mut RawControl);
    fn ASurfaceTransactionStats_getPreviousReleaseFenceFd(
        stats: *mut RawStats,
        control: *mut RawControl,
    ) -> c_int;
}

const TRANSPARENT: i8 = 1;
const OPAQUE: i8 = 2;

// Functions that came with Android 12, one version after the oldest that apps run on.
#[derive(Clone, Copy)]
struct Placing {
    set_position: SetPosition,
    set_scale: SetScale,
    set_crop: SetCrop,
}

fn placing() -> Option<Placing> {
    static PLACING: LazyLock<Option<Placing>> = LazyLock::new(|| {
        let position = find_function(c"ASurfaceTransaction_setPosition")?;
        let scale = find_function(c"ASurfaceTransaction_setScale")?;
        let crop = find_function(c"ASurfaceTransaction_setCrop")?;
        // SAFETY: the NDK declares these functions with these signatures.
        unsafe {
            Some(Placing {
                set_position: std::mem::transmute::<*mut c_void, SetPosition>(position.as_ptr()),
                set_scale: std::mem::transmute::<*mut c_void, SetScale>(scale.as_ptr()),
                set_crop: std::mem::transmute::<*mut c_void, SetCrop>(crop.as_ptr()),
            })
        }
    });
    *PLACING
}

fn timeline_setter() -> Option<SetTimeline> {
    static SETTER: LazyLock<Option<SetTimeline>> = LazyLock::new(|| {
        let function = find_function(c"ASurfaceTransaction_setFrameTimeline")?;
        // SAFETY: the NDK declares this function with this signature.
        Some(unsafe { std::mem::transmute::<*mut c_void, SetTimeline>(function.as_ptr()) })
    });
    *SETTER
}

// It came with Android 14.
fn from_java() -> Option<FromJava> {
    static CONVERTER: LazyLock<Option<FromJava>> = LazyLock::new(|| {
        let function = find_function(c"ASurfaceControl_fromJava")?;
        // SAFETY: the NDK declares this function with this signature.
        Some(unsafe { std::mem::transmute::<*mut c_void, FromJava>(function.as_ptr()) })
    });
    *CONVERTER
}

// Before Android 12 there is no commit callback, and the one for the presented frame stands in.
fn set_commit_callback() -> SetCallback {
    static SETTER: LazyLock<SetCallback> = LazyLock::new(|| {
        let Some(function) = find_function(c"ASurfaceTransaction_setOnCommit") else {
            return ASurfaceTransaction_setOnComplete;
        };
        // SAFETY: the NDK declares this function with this signature.
        unsafe { std::mem::transmute::<*mut c_void, SetCallback>(function.as_ptr()) }
    });
    *SETTER
}

struct Control {
    raw: NonNull<RawControl>,
    shown: Mutex<Option<Arc<Memory>>>,
}

// SAFETY: surface controls are references counted across threads, and the transactions that take
// them may be made on any.
unsafe impl Send for Control {}
// SAFETY: as above.
unsafe impl Sync for Control {}

impl Drop for Control {
    fn drop(&mut self) {
        // SAFETY: `SurfaceControl` got this reference when it was created.
        unsafe { ASurfaceControl_release(self.raw.as_ptr()) };
    }
}

/// A surface of the compositor: with a buffer, with a color, or only to hold others.
#[derive(Clone)]
pub struct SurfaceControl(Arc<Control>);

impl SurfaceControl {
    fn new(raw: *mut RawControl) -> io::Result<Self> {
        let raw = NonNull::new(raw).ok_or(io::ErrorKind::BrokenPipe)?;
        Ok(Self(Arc::new(Control {
            raw,
            shown: Mutex::new(None),
        })))
    }

    /// Creates a surface over the content of a window.
    pub fn over_window(window: &Window, name: &CStr) -> io::Result<Self> {
        // SAFETY: the window is alive, and the name is a C string.
        Self::new(unsafe {
            ASurfaceControl_createFromWindow(window.raw_parent_of_others(), name.as_ptr())
        })
    }

    /// Creates a surface that is on no screen until it is put inside of another. Returns `None` before
    /// Android 14.
    pub fn off_screen() -> Option<Self> {
        let from_java = from_java()?;
        let made = attached(|env| {
            let kind = jni_str!("android/view/SurfaceControl$Builder");
            let builder = env.new_object(kind, jni_sig!("()V"), &[])?;
            let name = env.new_string("aratu")?;
            env.call_method(
                &builder,
                jni_str!("setName"),
                jni_sig!("(Ljava/lang/String;)Landroid/view/SurfaceControl$Builder;"),
                &[(&name).into()],
            )?;
            let build = jni_sig!("()Landroid/view/SurfaceControl;");
            let made = env
                .call_method(&builder, jni_str!("build"), build, &[])?
                .l()?;
            // SAFETY: the object is a surface that is valid, and the caller gets a reference.
            let surface = Self::new(unsafe { from_java(env.get_raw(), made.as_raw()) });
            env.call_method(&made, jni_str!("release"), jni_sig!("()V"), &[])?;
            Ok(surface.ok())
        });
        made.ok().flatten()
    }

    /// Creates a surface inside of another, which moves, cuts and fades it.
    pub fn inside(parent: &Self, name: &CStr) -> io::Result<Self> {
        // SAFETY: the parent is alive, and the name is a C string.
        Self::new(unsafe { ASurfaceControl_create(parent.raw(), name.as_ptr()) })
    }

    fn raw(&self) -> *mut RawControl {
        self.0.raw.as_ptr()
    }
}

/// Changes to surfaces, which show together after `apply`.
pub struct SurfaceTransaction {
    raw: NonNull<RawTransaction>,
    placing: Placing,
    has_changes: bool,
    replaced: Vec<(Arc<Control>, Arc<Memory>)>,
}

// SAFETY: a transaction is only a list of changes until it is applied, from any thread.
unsafe impl Send for SurfaceTransaction {}

impl Drop for SurfaceTransaction {
    fn drop(&mut self) {
        // SAFETY: `new` created it.
        unsafe { ASurfaceTransaction_delete(self.raw.as_ptr()) };
    }
}

impl SurfaceTransaction {
    /// Returns `None` before Android 13, whose windows take no surfaces of others.
    pub fn new() -> Option<Self> {
        let placing = placing().filter(|_| timeline_setter().is_some())?;
        // SAFETY: it has no arguments.
        let raw = NonNull::new(unsafe { ASurfaceTransaction_create() })?;
        Some(Self {
            raw,
            placing,
            has_changes: false,
            replaced: Vec::new(),
        })
    }

    fn change(&mut self) -> *mut RawTransaction {
        self.has_changes = true;
        self.raw.as_ptr()
    }

    pub fn set_position(&mut self, surface: &SurfaceControl, [x, y]: [i32; 2]) {
        // SAFETY: the transaction and the surface are alive.
        unsafe { (self.placing.set_position)(self.change(), surface.raw(), x, y) };
    }

    /// Shows a surface and those inside of it larger or smaller, from its first pixel.
    pub fn set_scale(&mut self, surface: &SurfaceControl, [across, down]: [f32; 2]) {
        // SAFETY: the transaction and the surface are alive.
        unsafe { (self.placing.set_scale)(self.change(), surface.raw(), across, down) };
    }

    /// Cuts a surface and those inside of it, in its own pixels.
    pub fn set_crop(&mut self, surface: &SurfaceControl, [left, top, right, bottom]: [i32; 4]) {
        let crop = ARect {
            left,
            top,
            right,
            bottom,
        };
        // SAFETY: the transaction, the surface and the rectangle are alive.
        unsafe { (self.placing.set_crop)(self.change(), surface.raw(), &raw const crop) };
    }

    pub fn set_order(&mut self, surface: &SurfaceControl, order: i32) {
        // SAFETY: the transaction and the surface are alive.
        unsafe { ASurfaceTransaction_setZOrder(self.change(), surface.raw(), order) };
    }

    /// Shows a surface as clearly as this, from 0 to 1.
    pub fn set_opacity(&mut self, surface: &SurfaceControl, opacity: f32) {
        let opacity = opacity.clamp(0.0, 1.0);
        // SAFETY: the transaction and the surface are alive. The system ends the app for other opacities.
        unsafe { ASurfaceTransaction_setBufferAlpha(self.change(), surface.raw(), opacity) };
    }

    pub fn set_visible(&mut self, surface: &SurfaceControl, is_visible: bool) {
        let visibility = i8::from(is_visible);
        // SAFETY: the transaction and the surface are alive.
        unsafe { ASurfaceTransaction_setVisibility(self.change(), surface.raw(), visibility) };
    }

    /// Fills a surface that has no buffer.
    pub fn set_color(&mut self, surface: &SurfaceControl, Rgba(color): Rgba) {
        let [r, g, b, alpha] = color.map(|side| f32::from(side) / 255.0);
        let space = ADataSpace::ADATASPACE_SRGB;
        // SAFETY: the transaction and the surface are alive.
        unsafe {
            ASurfaceTransaction_setColor(self.change(), surface.raw(), r, g, b, alpha, space);
        }
    }

    pub fn set_buffer(
        &mut self,
        surface: &SurfaceControl,
        SharedBuffer(memory): &SharedBuffer,
        is_opaque: bool,
    ) {
        let transparency = if is_opaque { OPAQUE } else { TRANSPARENT };
        // SAFETY: the transaction, the surface and the buffer are alive, and the system takes the
        // fence.
        unsafe {
            let (transaction, surface) = (self.change(), surface.raw());
            let fence = memory.take_written();
            ASurfaceTransaction_setBuffer(transaction, surface, memory.raw().as_ptr(), fence);
            ASurfaceTransaction_setBufferTransparency(transaction, surface, transparency);
        }
        memory.shown();
        self.replace_shown(surface, Some(Arc::clone(memory)));
    }

    /// Puts a surface inside of another, with those that it has.
    pub fn put_inside(&mut self, surface: &SurfaceControl, parent: &SurfaceControl) {
        // SAFETY: the transaction and the surfaces are alive.
        unsafe { ASurfaceTransaction_reparent(self.change(), surface.raw(), parent.raw()) };
    }

    /// Takes a surface off the screen, with those inside of it.
    pub fn remove(&mut self, surface: &SurfaceControl) {
        // SAFETY: the transaction and the surface are alive, and the parent may be null.
        unsafe {
            ASurfaceTransaction_reparent(self.change(), surface.raw(), std::ptr::null_mut());
        }
        self.replace_shown(surface, None);
    }

    fn replace_shown(&mut self, surface: &SurfaceControl, now: Option<Arc<Memory>>) {
        let mut shown = (surface.0.shown.lock()).unwrap_or_else(PoisonError::into_inner);
        if let Some(before) = std::mem::replace(&mut *shown, now) {
            self.replaced.push((Arc::clone(&surface.0), before));
        }
    }

    /// Returns whether the memory of a buffer is free again once it is applied.
    pub fn frees_memory(&self) -> bool {
        !self.replaced.is_empty()
    }

    /// Shows the changes. With the number of a `Timeline` that is not before the frame that it is for,
    /// and the system can tell whether it was late. Without one it is as soon as it can.
    pub fn apply(&mut self, timeline: Option<i64>) {
        if !std::mem::take(&mut self.has_changes) {
            return;
        }
        if let Some((set_timeline, number)) = timeline_setter().zip(timeline) {
            // SAFETY: the transaction is alive.
            unsafe { set_timeline(self.raw.as_ptr(), number) };
        }
        if !self.replaced.is_empty() {
            let replaced = std::mem::take(&mut self.replaced);
            let context = Box::into_raw(Box::new(replaced)).cast();
            // SAFETY: the transaction is alive, and `context` lives until the callback.
            unsafe {
                ASurfaceTransaction_setOnComplete(self.raw.as_ptr(), context, release_replaced);
            }
        }
        // SAFETY: the transaction is alive.
        unsafe { ASurfaceTransaction_apply(self.raw.as_ptr()) };
    }
}

unsafe extern "C" fn release_replaced(context: *mut c_void, stats: *mut RawStats) {
    let (mut controls, mut count) = (std::ptr::null_mut(), 0);
    // SAFETY: `stats` is valid in this callback, and the others for writes.
    unsafe {
        ASurfaceTransactionStats_getASurfaceControls(stats, &raw mut controls, &raw mut count);
    }
    let known = if controls.is_null() {
        &[]
    } else {
        // SAFETY: the system made this list with this length.
        unsafe { std::slice::from_raw_parts(controls, count) }
    };
    // SAFETY: `apply` leaked this box for this call alone.
    let replaced = unsafe { Box::from_raw(context.cast::<Vec<(Arc<Control>, Arc<Memory>)>>()) };
    for (control, memory) in *replaced {
        let raw = control.raw.as_ptr();
        let fence = if known.contains(&raw) {
            // SAFETY: the surface is among those of the transaction.
            unsafe { ASurfaceTransactionStats_getPreviousReleaseFenceFd(stats, raw) }
        } else {
            -1
        };
        // SAFETY: the system gave this descriptor to the callback, unless it is negative.
        memory.released((fence >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fence) }));
    }
    if !controls.is_null() {
        // SAFETY: the list came from the system, and is not used after.
        unsafe { ASurfaceTransactionStats_releaseASurfaceControls(controls) };
    }
}

/// Runs `callback`, on a system thread, after the compositor commits all the pending transactions.
pub fn after_commit(callback: impl FnOnce() + Send + 'static) {
    unsafe extern "C" fn run<F: FnOnce()>(callback: *mut c_void, _: *mut RawStats) {
        // SAFETY: `after_commit` leaked this box for this call alone.
        let callback = unsafe { Box::from_raw(callback.cast::<F>()) };
        callback();
    }
    fn runner_of<F: FnOnce()>(_: &F) -> Callback {
        run::<F>
    }
    let runner = runner_of(&callback);
    let context = Box::into_raw(Box::new(callback)).cast();
    // SAFETY: the transaction is only used here, and `context` lives until the callback.
    unsafe {
        let transaction = ASurfaceTransaction_create();
        set_commit_callback()(transaction, context, runner);
        ASurfaceTransaction_apply(transaction);
        ASurfaceTransaction_delete(transaction);
    }
}
