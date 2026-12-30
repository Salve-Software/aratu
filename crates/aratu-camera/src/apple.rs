//! `AVCaptureSession`, on iOS and macOS.

#[cfg(feature = "codes")]
mod codes;

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use aratu_system::Permission;
use aratu_system::cache_directory;
use aratu_ui::{NativeView, ReplySender, on_cleanup};
use block2::RcBlock;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject, NSObjectProtocol};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, extern_class,
    msg_send,
};
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSData, NSError, NSString};

use crate::{Facing, Options, Preview as SharedPreview};

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeVideo: &'static NSString;
    static AVLayerVideoGravityResizeAspectFill: &'static NSString;
}

const POSITION_BACK: isize = 1;
const POSITION_FRONT: isize = 2;
const TORCH_OFF: isize = 0;
const TORCH_ON: isize = 1;
#[cfg(target_os = "ios")]
const PORTRAIT_DEGREES: f64 = 90.0;

type PathSender = ReplySender<Option<PathBuf>>;

#[cfg(target_os = "ios")]
extern_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UIView"]
    struct SystemView;
);

#[cfg(target_os = "macos")]
extern_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NSView"]
    struct SystemView;
);

define_class!(
    // SAFETY: the views of both systems may be subclassed, and `PreviewView` has no `Drop`.
    #[unsafe(super(SystemView, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuCameraView"]
    struct PreviewView;

    impl PreviewView {
        #[unsafe(method(layerClass))]
        fn layer_class() -> &'static AnyClass {
            class!(AVCaptureVideoPreviewLayer)
        }
    }
);

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `PhotoDelegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "AratuPhotoDelegate"]
    #[ivars = Mutex<Option<PathSender>>]
    struct PhotoDelegate;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for PhotoDelegate {}

    impl PhotoDelegate {
        #[unsafe(method(captureOutput:didFinishProcessingPhoto:error:))]
        fn did_finish(&self, _output: &AnyObject, photo: &AnyObject, error: Option<&NSError>) {
            // SAFETY: the photo has this method, which returns nil when it cannot encode it.
            let data: Option<Retained<NSData>> =
                unsafe { msg_send![photo, fileDataRepresentation] };
            let photo = data.filter(|_| error.is_none()).map(|data| data.to_vec());
            let sender = self.ivars().lock().unwrap_or_else(PoisonError::into_inner).take();
            if let (Some(sender), Some(photo)) = (sender, photo) {
                let write = move || sender.send(save(&photo));
                let _ = thread::Builder::new().name("aratu-photo".into()).spawn(write);
            }
        }
    }
);

impl PhotoDelegate {
    fn new(sender: PathSender) -> Retained<Self> {
        // SAFETY: `init` of `NSObject` is the initializer of the class.
        unsafe {
            let delegate: Allocated<Self> = msg_send![Self::class(), alloc];
            let delegate = delegate.set_ivars(Mutex::new(Some(sender)));
            msg_send![super(delegate), init]
        }
    }

    fn is_waiting(&self) -> bool {
        let sender = self.ivars().lock();
        sender.unwrap_or_else(PoisonError::into_inner).is_some()
    }
}

pub(crate) fn save(photo: &[u8]) -> Option<PathBuf> {
    let directory = cache_directory().join("photos");
    let is_jpeg = photo.starts_with(&[0xff, 0xd8]);
    let extension = if is_jpeg { "jpg" } else { "heic" };
    let path = directory.join(format!("{}.{extension}", unique_name()));
    fs::create_dir_all(directory).ok()?;
    fs::write(&path, photo).ok()?;
    Some(path)
}

fn unique_name() -> String {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    let number = LAST.fetch_add(1, Ordering::Relaxed);
    format!("{}-{number}", time.unwrap_or_default().as_millis())
}

struct Shared(Retained<AnyObject>);

// SAFETY: a capture session may be started and stopped on any thread, which can take long.
unsafe impl Send for Shared {}

pub(crate) struct Preview {
    session: Retained<AnyObject>,
    output: Retained<AnyObject>,
    device: Cell<Option<(Facing, Retained<AnyObject>)>>,
    delegates: RefCell<Vec<Retained<PhotoDelegate>>>,
    #[cfg(feature = "codes")]
    codes: RefCell<Option<codes::CodeOutput>>,
}

impl Preview {
    fn new() -> Self {
        // SAFETY: both classes have this initializer, and the session these methods.
        unsafe {
            let session: Retained<AnyObject> = msg_send![class!(AVCaptureSession), new];
            let output: Retained<AnyObject> = msg_send![class!(AVCapturePhotoOutput), new];
            let can_add: bool = msg_send![&*session, canAddOutput: &*output];
            if can_add {
                let _: () = msg_send![&*session, addOutput: &*output];
            }
            Self {
                session,
                output,
                device: Cell::new(None),
                delegates: RefCell::default(),
                #[cfg(feature = "codes")]
                codes: RefCell::default(),
            }
        }
    }

    fn device(&self) -> Option<(Facing, Retained<AnyObject>)> {
        let device = self.device.take();
        self.device.set(device.clone());
        device
    }

    pub(crate) fn set_facing(&self, facing: Facing) {
        if self.device().is_some_and(|(current, _)| current == facing) {
            return;
        }
        let Some((device, input)) = open_device(facing) else {
            return;
        };
        // SAFETY: the inputs change between `beginConfiguration` and `commitConfiguration`.
        unsafe {
            let _: () = msg_send![&*self.session, beginConfiguration];
            let inputs: Retained<objc2_foundation::NSArray<AnyObject>> =
                msg_send![&*self.session, inputs];
            for old in &inputs {
                let _: () = msg_send![&*self.session, removeInput: &*old];
            }
            let can_add: bool = msg_send![&*self.session, canAddInput: &*input];
            if can_add {
                let _: () = msg_send![&*self.session, addInput: &*input];
            }
            let _: () = msg_send![&*self.session, commitConfiguration];
        }
        self.device.set(Some((facing, device)));
    }

    pub(crate) fn set_torch(&self, is_on: bool) {
        let Some((_, device)) = self.device() else {
            return;
        };
        let mode = if is_on { TORCH_ON } else { TORCH_OFF };
        // SAFETY: the mode is one that the device supports, and changes while it is locked.
        unsafe {
            let is_supported: bool = msg_send![&*device, isTorchModeSupported: mode];
            let no_error: *mut *mut NSError = std::ptr::null_mut();
            if is_supported && msg_send![&*device, lockForConfiguration: no_error] {
                let _: () = msg_send![&*device, setTorchMode: mode];
                let _: () = msg_send![&*device, unlockForConfiguration];
            }
        }
    }

    pub(crate) fn take_photo(&self, sender: PathSender) {
        // SAFETY: a photo needs an active connection. The output does not keep the delegate, so this does.
        unsafe {
            let connection: Option<Retained<AnyObject>> =
                msg_send![&*self.output, connectionWithMediaType: AVMediaTypeVideo];
            let Some(connection) = connection else {
                return sender.send(None);
            };
            let is_active: bool = msg_send![&*connection, isActive];
            if !is_active {
                return sender.send(None);
            }
            turn_upright(&connection);
            let settings: Retained<AnyObject> =
                msg_send![class!(AVCapturePhotoSettings), photoSettings];
            let delegate = PhotoDelegate::new(sender);
            let _: () = msg_send![
                &*self.output,
                capturePhotoWithSettings: &*settings,
                delegate: &*delegate
            ];
            let mut delegates = self.delegates.borrow_mut();
            delegates.retain(|earlier| earlier.is_waiting());
            delegates.push(delegate);
        }
    }

    fn start(&self) {
        let session = Shared(self.session.clone());
        thread::spawn(move || {
            let Shared(session) = { session };
            // SAFETY: the method blocks until the camera is open, so it has a thread.
            let _: () = unsafe { msg_send![&*session, startRunning] };
        });
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        let session = Shared(self.session.clone());
        thread::spawn(move || {
            let Shared(session) = { session };
            // SAFETY: the method blocks until the camera is closed, so it has a thread.
            let _: () = unsafe { msg_send![&*session, stopRunning] };
        });
    }
}

#[cfg(target_os = "ios")]
unsafe fn turn_upright(connection: &AnyObject) {
    // SAFETY: the angle is set only if the connection supports it.
    unsafe {
        let is_supported: bool =
            msg_send![connection, isVideoRotationAngleSupported: PORTRAIT_DEGREES];
        if is_supported {
            let _: () = msg_send![connection, setVideoRotationAngle: PORTRAIT_DEGREES];
        }
    }
}

#[cfg(target_os = "macos")]
unsafe fn turn_upright(_connection: &AnyObject) {}

fn open_device(facing: Facing) -> Option<(Retained<AnyObject>, Retained<AnyObject>)> {
    let position = match facing {
        Facing::Back => POSITION_BACK,
        Facing::Front => POSITION_FRONT,
    };
    // SAFETY: the types are constants of the framework, and both results may be nil.
    unsafe {
        let kind = NSString::from_str("AVCaptureDeviceTypeBuiltInWideAngleCamera");
        let device: Option<Retained<AnyObject>> = msg_send![
            class!(AVCaptureDevice),
            defaultDeviceWithDeviceType: &*kind,
            mediaType: AVMediaTypeVideo,
            position: position
        ];
        let device: Option<Retained<AnyObject>> = match device {
            Some(device) => Some(device),
            None => {
                msg_send![class!(AVCaptureDevice), defaultDeviceWithMediaType: AVMediaTypeVideo]
            }
        };
        let device = device?;
        let no_error: *mut *mut NSError = std::ptr::null_mut();
        let input: Option<Retained<AnyObject>> = msg_send![
            class!(AVCaptureDeviceInput),
            deviceInputWithDevice: &*device,
            error: no_error
        ];
        Some((device, input?))
    }
}

pub(crate) fn native_view(
    shared: SharedPreview,
    (facing, is_torch_on, prepare): Options,
) -> NativeView {
    NativeView::new(move |main| {
        let preview = Preview::new();
        let view = view_of(&preview.session, main);
        preview.set_facing(facing);
        preview.set_torch(is_torch_on);
        if let Some(prepare) = &prepare {
            prepare(&preview);
        }
        preview.start();
        *shared.borrow_mut() = Some(preview);
        on_cleanup(move || *shared.borrow_mut() = None);
        view
    })
}

fn view_of(session: &AnyObject, main: MainThreadMarker) -> Retained<AnyObject> {
    // SAFETY: these are the initializers and properties of the view and its layer.
    unsafe {
        let view: Retained<PreviewView> =
            msg_send![PreviewView::alloc(main), initWithFrame: CGRect::ZERO];
        #[cfg(target_os = "macos")]
        {
            let layer: Retained<AnyObject> = msg_send![class!(AVCaptureVideoPreviewLayer), new];
            let _: () = msg_send![&*view, setLayer: &*layer];
            let _: () = msg_send![&*view, setWantsLayer: true];
        }
        let layer: Retained<AnyObject> = msg_send![&*view, layer];
        let _: () = msg_send![&*layer, setVideoGravity: AVLayerVideoGravityResizeAspectFill];
        let _: () = msg_send![&*layer, setSession: session];
        Retained::cast_unchecked(view)
    }
}

const NOT_DETERMINED: isize = 0;
const AUTHORIZED: isize = 3;

pub(crate) fn permission() -> Permission {
    // SAFETY: the class has this method, which returns an `NSInteger`.
    let status: isize = unsafe {
        msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: AVMediaTypeVideo]
    };
    match status {
        NOT_DETERMINED => Permission::Undecided,
        AUTHORIZED => Permission::Granted,
        _ => Permission::Denied,
    }
}

pub(crate) fn request_permission(sender: ReplySender<()>) {
    let sender = Mutex::new(Some(sender));
    let on_answer = RcBlock::new(move |_is_allowed: Bool| {
        drop(sender.lock().unwrap_or_else(PoisonError::into_inner).take());
    });
    // SAFETY: the class copies the block and calls it once, on a queue of its own.
    unsafe {
        let _: () = msg_send![
            class!(AVCaptureDevice),
            requestAccessForMediaType: AVMediaTypeVideo,
            completionHandler: &*on_answer
        ];
    }
}

#[cfg(target_os = "ios")]
pub(crate) fn open_camera(sender: PathSender) {
    crate::system_camera::show(sender);
}

#[cfg(target_os = "macos")]
pub(crate) fn open_camera(sender: PathSender) {
    sender.send(None);
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn photos_that_are_saved_at_once_have_names_of_their_own() {
        let names = || (0..1_000).map(|_| unique_name()).collect::<Vec<_>>();
        let all: HashSet<_> = thread::scope(|scope| {
            let threads: Vec<_> = (0..4).map(|_| scope.spawn(names)).collect();
            let named = threads.into_iter().map(|it| it.join().expect("names"));
            named.flatten().collect()
        });
        assert_eq!(all.len(), 4_000);
    }
}
