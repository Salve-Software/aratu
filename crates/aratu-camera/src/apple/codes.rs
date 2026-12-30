//! `AVCaptureMetadataOutput`: the system reads the codes, and no frame comes to the app.

use std::time::Instant;

use aratu_codes::{Code, CodeKind};
use dispatch2::DispatchQueue;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{ClassType, DefinedClass, class, define_class, msg_send};
use objc2_foundation::{NSArray, NSError, NSString};

use super::Preview;
use crate::codes::CodeWatch;

const FOCUS_NEAR: isize = 1;

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMetadataObjectTypeQRCode: &'static NSString;
    static AVMetadataObjectTypeEAN13Code: &'static NSString;
    static AVMetadataObjectTypeEAN8Code: &'static NSString;
    static AVMetadataObjectTypeCode128Code: &'static NSString;
    static AVMetadataObjectTypeInterleaved2of5Code: &'static NSString;
    static AVMetadataObjectTypeITF14Code: &'static NSString;
}

fn types() -> [(CodeKind, &'static NSString); 6] {
    // SAFETY: these are constants of the framework, which every system that Aratu supports has.
    unsafe {
        [
            (CodeKind::Qr, AVMetadataObjectTypeQRCode),
            (CodeKind::Ean13, AVMetadataObjectTypeEAN13Code),
            (CodeKind::Ean8, AVMetadataObjectTypeEAN8Code),
            (CodeKind::Code128, AVMetadataObjectTypeCode128Code),
            (CodeKind::Itf, AVMetadataObjectTypeInterleaved2of5Code),
            (CodeKind::Itf, AVMetadataObjectTypeITF14Code),
        ]
    }
}

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `CodeDelegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "AratuCodeDelegate"]
    #[ivars = CodeWatch]
    struct CodeDelegate;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for CodeDelegate {}

    impl CodeDelegate {
        #[unsafe(method(captureOutput:didOutputMetadataObjects:fromConnection:))]
        fn did_output(
            &self,
            _output: &AnyObject,
            objects: &NSArray<AnyObject>,
            _connection: &AnyObject,
        ) {
            self.ivars().see(objects.iter().filter_map(|object| code_of(&object)), Instant::now());
        }
    }
);

fn code_of(object: &AnyObject) -> Option<Code> {
    // SAFETY: every object of an output has a type, and those with a code this text, which may be nil.
    unsafe {
        let kind: Retained<NSString> = msg_send![object, type];
        let kind = types().into_iter().find(|(_, name)| **name == *kind)?.0;
        let text: Option<Retained<NSString>> = msg_send![object, stringValue];
        Some(Code::new(kind, text?.to_string()))
    }
}

pub(super) struct CodeOutput {
    output: Retained<AnyObject>,
    delegate: Retained<CodeDelegate>,
}

impl CodeOutput {
    fn new(session: &AnyObject, watch: &CodeWatch) -> Option<Self> {
        // SAFETY: the output has this initializer and these methods, and a queue that it keeps. It does not keep
        // the delegate, so this does.
        unsafe {
            let output: Retained<AnyObject> = msg_send![class!(AVCaptureMetadataOutput), new];
            let can_add: bool = msg_send![session, canAddOutput: &*output];
            if !can_add {
                return None;
            }
            let _: () = msg_send![session, addOutput: &*output];
            let delegate: Allocated<CodeDelegate> = msg_send![CodeDelegate::class(), alloc];
            let delegate = delegate.set_ivars(watch.clone());
            let delegate: Retained<CodeDelegate> = msg_send![super(delegate), init];
            let queue = DispatchQueue::new("aratu-codes", None);
            let _: () = msg_send![&*output, setMetadataObjectsDelegate: &*delegate, queue: &*queue];
            Some(Self { output, delegate })
        }
    }

    // It takes only types that the camera which is open now can read, and throws for others.
    fn ask_for_types(&self) {
        // SAFETY: both are properties of the output, and each of these types is available.
        unsafe {
            let available: Retained<NSArray<NSString>> =
                msg_send![&*self.output, availableMetadataObjectTypes];
            let kinds = &self.delegate.ivars().kinds;
            let wanted = types()
                .into_iter()
                .filter(|(kind, name)| kinds.contains(kind) && available.containsObject(name));
            let wanted: Vec<&NSString> = wanted.map(|(_, name)| name).collect();
            let wanted = NSArray::from_slice(&wanted);
            let _: () = msg_send![&*self.output, setMetadataObjectTypes: &*wanted];
        }
    }
}

impl Preview {
    pub(crate) fn watch(&self, watch: &CodeWatch) {
        let mut codes = self.codes.borrow_mut();
        if codes.is_none() {
            *codes = CodeOutput::new(&self.session, watch);
        }
        if let Some(codes) = &*codes {
            codes.ask_for_types();
            self.focus_near();
        }
    }

    fn focus_near(&self) {
        let Some((_, device)) = self.device() else {
            return;
        };
        // SAFETY: the restriction is one that the device supports, and changes while it is locked.
        unsafe {
            let is_supported: bool = msg_send![&*device, isAutoFocusRangeRestrictionSupported];
            let no_error: *mut *mut NSError = std::ptr::null_mut();
            if is_supported && msg_send![&*device, lockForConfiguration: no_error] {
                let _: () = msg_send![&*device, setAutoFocusRangeRestriction: FOCUS_NEAR];
                let _: () = msg_send![&*device, unlockForConfiguration];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, column, listen_outside_as, signal};

    use super::*;
    use crate::codes::ON_TAPE;

    define_class!(
        // SAFETY: `NSObject` has no requirements for subclasses, and `Seen` has no `Drop`.
        #[unsafe(super(NSObject))]
        #[name = "AratuSeenByTest"]
        #[ivars = (&'static NSString, Retained<NSString>)]
        struct Seen;

        impl Seen {
            #[unsafe(method_id(type))]
            fn kind(&self) -> Retained<NSString> {
                self.ivars().0.into()
            }

            #[unsafe(method_id(stringValue))]
            fn text(&self) -> Retained<NSString> {
                self.ivars().1.clone()
            }
        }
    );

    fn seen(kind: &'static NSString, text: &str) -> Retained<AnyObject> {
        // SAFETY: `init` of `NSObject` is the initializer of the class.
        unsafe {
            let seen: Allocated<Seen> = msg_send![Seen::class(), alloc];
            let seen = seen.set_ivars((kind, NSString::from_str(text)));
            let seen: Retained<Seen> = msg_send![super(seen), init];
            Retained::cast_unchecked(seen)
        }
    }

    #[test]
    fn what_the_system_reads_is_heard_by_the_app() {
        let heard = signal(Vec::new());
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            let hear = move |code| heard.update(|heard: &mut Vec<Code>| heard.push(code));
            let sender = listen_outside_as("codes", ON_TAPE, hear).expect("no tape is played");
            let watch = CodeWatch::new([CodeKind::Qr, CodeKind::Itf], sender);
            let preview = Preview::new();
            preview.watch(&watch);
            let codes = preview.codes.borrow();
            let codes = codes.as_ref().expect("a session takes the output");
            // SAFETY: the delegate has this method, and reads no more than these objects have.
            unsafe {
                let seen = NSArray::from_retained_slice(&[
                    seen(AVMetadataObjectTypeQRCode, "https://tide.example/7"),
                    seen(AVMetadataObjectTypeEAN8Code, "96385074"),
                    seen(AVMetadataObjectTypeITF14Code, "14012345678905"),
                ]);
                let nothing: Retained<NSObject> = msg_send![class!(NSObject), new];
                let _: () = msg_send![
                    &*codes.delegate,
                    captureOutput: &*codes.output,
                    didOutputMetadataObjects: &*seen,
                    fromConnection: &*nothing
                ];
            }
            column()
        });
        app.settle();
        let itf = Code::new(CodeKind::Itf, "14012345678905");
        assert_eq!(
            heard.get(),
            [Code::new(CodeKind::Qr, "https://tide.example/7"), itf]
        );
    }
}
