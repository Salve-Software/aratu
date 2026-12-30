//! What the extension in Swift asks for, and how the app tells it that there is something new.

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, LazyLock, OnceLock};
use std::thread;

use aratu_ui::Appearance;
use aratu_ui::images::Apart;
use objc2_foundation::{NSBundle, NSFileManager, NSString, ns_string};

use crate::{Size, Widgets, drawing};

const FRAMEWORK: &str = "AratuWidgets.framework";
const RTLD_DEFAULT: *mut c_void = -2_isize as *mut c_void;

/// As `AratuRequest` in the header for Swift.
#[doc(hidden)]
#[repr(C)]
pub struct Request {
    name: *const c_char,
    width: f32,
    height: f32,
    pixels_per_point: f32,
    text_scale: f32,
    unix_millis: i64,
    size: u8,
    is_dark: bool,
}

/// As `AratuDrawn` there. The pixels stay until they are released, and the rest until the call ends.
#[doc(hidden)]
#[repr(C)]
pub struct Drawn {
    pixels: *const u8,
    width: i32,
    height: i32,
    owner: *mut c_void,
    release: extern "C" fn(*mut c_void, *const c_void, usize),
    told: *const c_char,
}

/// Gets the context of the caller, and what was drawn.
#[doc(hidden)]
pub type Taken = extern "C" fn(*mut c_void, *const Drawn);

type Job = Box<dyn FnOnce() + Send>;

static PAINTER: LazyLock<Sender<Job>> = LazyLock::new(|| {
    let (sender, jobs) = channel::<Job>();
    let painter = thread::Builder::new().name("aratu-widgets".into());
    let painter = painter.spawn(move || jobs.into_iter().for_each(|job| job()));
    painter.expect("a thread");
    sender
});

/// Draws the widget that `request` points at, and hands it over before it returns.
#[doc(hidden)]
pub unsafe fn draw_for_swift(
    widgets: &'static Widgets,
    request: *const Request,
    context: *mut c_void,
    taken: Taken,
) {
    // SAFETY: the caller says so.
    let (request, name) = unsafe { (&*request, CStr::from_ptr((*request).name)) };
    let name = name.to_string_lossy().into_owned();
    let size = [Size::Small, Size::Medium, Size::Large][usize::from(request.size.min(2))];
    let apart = Apart {
        size: [request.width, request.height],
        pixels_per_point: request.pixels_per_point,
        text_scale: request.text_scale,
        appearance: if request.is_dark {
            Appearance::Dark
        } else {
            Appearance::Light
        },
        unix_millis: request.unix_millis,
    };
    let (sender, drawn) = channel();
    let job = move || {
        let _ = sender.send(drawing::draw(widgets, &name, size, &apart));
    };
    let _ = PAINTER.send(Box::new(job));
    let Ok(Some((image, told))) = drawn.recv() else {
        return;
    };
    let told = serde_json::to_string(&told).unwrap_or_default();
    let told = CString::new(told).unwrap_or_default();
    let pixels = image.own_pixels();
    let drawn = Drawn {
        pixels: pixels.as_ptr(),
        width: image.width() as i32,
        height: image.height() as i32,
        owner: Arc::into_raw(pixels).cast_mut().cast(),
        release,
        told: told.as_ptr(),
    };
    taken(context, &raw const drawn);
}

extern "C" fn release(owner: *mut c_void, _pixels: *const c_void, _length: usize) {
    // SAFETY: `draw_for_swift` gave the owner to Swift, whose picture releases it once.
    drop(unsafe { Arc::from_raw(owner.cast::<Vec<u8>>()) });
}

// The tool writes the name of the group into both, the app and its extension.
pub(crate) fn shared_folder() -> Option<PathBuf> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    let find = || {
        let group = NSBundle::mainBundle().objectForInfoDictionaryKey(ns_string!("AratuGroup"))?;
        let group = group.downcast::<NSString>().ok()?;
        let files = NSFileManager::defaultManager();
        let folder = files.containerURLForSecurityApplicationGroupIdentifier(&group)?;
        Some(PathBuf::from(folder.path()?.to_string()))
    };
    FOLDER.get_or_init(find).clone()
}

// `WidgetKit` is for Swift alone, and loading it takes a while.
pub(crate) fn draw_again() {
    static TOLD: OnceLock<Option<extern "C" fn()>> = OnceLock::new();
    if let Some(tell) = TOLD.get_or_init(loaded) {
        tell();
    }
}

fn loaded() -> Option<extern "C" fn()> {
    let folder = NSBundle::mainBundle().privateFrameworksPath()?;
    let framework = NSString::from_str(&format!("{folder}/{FRAMEWORK}"));
    let framework = NSBundle::bundleWithPath(&framework)?;
    // SAFETY: the framework is that of this crate, and does nothing as it is loaded.
    if !unsafe { framework.load() } {
        return None;
    }
    unsafe extern "C" {
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    // SAFETY: the name ends in a zero, and is that of a function without arguments.
    unsafe {
        let tell = dlsym(RTLD_DEFAULT, c"aratu_draw_widgets_again".as_ptr());
        (!tell.is_null()).then(|| std::mem::transmute::<*mut c_void, extern "C" fn()>(tell))
    }
}
