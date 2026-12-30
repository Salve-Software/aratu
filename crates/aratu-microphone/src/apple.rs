//! `AVAudioRecorder`.

use std::path::Path;
use std::sync::{Mutex, Once, PoisonError};

use aratu_system::{
    Microphone, Permission, load_system_framework, set_microphone, text_of_framework,
};
use aratu_ui::ReplySender;
use block2::RcBlock;
use objc2::msg_send;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2_foundation::{NSDictionary, NSError, NSNumber, NSString, NSURL};

// `kAudioFormatMPEG4AAC`.
const AAC: u32 = u32::from_be_bytes(*b"aac ");
const SAMPLES_IN_SECOND: f64 = 44_100.0;
const BITS_IN_SECOND: i32 = 64_000;
const NOT_DETERMINED: isize = 0;
const AUTHORIZED: isize = 3;

fn class_of(name: &'static std::ffi::CStr) -> &'static AnyClass {
    static LOADED: Once = Once::new();
    LOADED.call_once(|| load_system_framework("AVFoundation"));
    AnyClass::get(name).unwrap_or_else(|| panic!("{name:?} is in no framework"))
}

pub(crate) struct Engine {
    recorder: Retained<AnyObject>,
    hold: Hold,
}

// Ends with the recording, or with the attempt to begin one.
struct Hold;

impl Hold {
    fn take() -> Option<Self> {
        let hold = Self;
        set_microphone(Microphone::Open).then_some(hold)
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        set_microphone(Microphone::Closed);
    }
}

impl crate::worker::Engine for Engine {
    fn begin(file: &Path) -> Option<Self> {
        let hold = Hold::take()?;
        let class = class_of(c"AVAudioRecorder");
        let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
        let numbers = [
            (c"AVFormatIDKey", NSNumber::new_u32(AAC)),
            (c"AVSampleRateKey", NSNumber::new_f64(SAMPLES_IN_SECOND)),
            (c"AVNumberOfChannelsKey", NSNumber::new_i32(1)),
            (c"AVEncoderBitRateKey", NSNumber::new_i32(BITS_IN_SECOND)),
        ];
        let names = numbers.each_ref().map(|(name, _)| text_of_framework(name));
        let numbers = numbers.each_ref().map(|(_, number)| &**number);
        let settings = NSDictionary::from_slices(&names, &numbers);
        let no_error: *mut *mut NSError = std::ptr::null_mut();
        // SAFETY: the class has this initializer, which returns nil for what it cannot record, and these methods.
        unsafe {
            let recorder: Allocated<AnyObject> = msg_send![class, alloc];
            let recorder: Option<Retained<AnyObject>> =
                msg_send![recorder, initWithURL: &*url, settings: &*settings, error: no_error];
            let recorder = recorder?;
            let _: () = msg_send![&*recorder, setMeteringEnabled: true];
            let is_going: bool = msg_send![&*recorder, record];
            is_going.then_some(Self { recorder, hold })
        }
    }

    fn go_on(&mut self) -> bool {
        // SAFETY: the recorder has this method, which returns whether it records.
        let goes_on =
            set_microphone(Microphone::Open) && unsafe { msg_send![&*self.recorder, record] };
        if !goes_on {
            set_microphone(Microphone::Paused);
        }
        goes_on
    }

    fn pause(&mut self) {
        // SAFETY: the recorder has this method.
        let _: () = unsafe { msg_send![&*self.recorder, pause] };
        set_microphone(Microphone::Paused);
    }

    fn is_going(&self) -> bool {
        // SAFETY: the recorder has this property, which is false once a call has stopped it.
        unsafe { msg_send![&*self.recorder, isRecording] }
    }

    fn decibels(&mut self) -> f32 {
        // SAFETY: the recorder has both methods, and one channel.
        unsafe {
            let _: () = msg_send![&*self.recorder, updateMeters];
            msg_send![&*self.recorder, peakPowerForChannel: 0_usize]
        }
    }

    fn end(self) -> bool {
        // SAFETY: the recorder has both methods.
        let time: f64 = unsafe {
            let time = msg_send![&*self.recorder, currentTime];
            let _: () = msg_send![&*self.recorder, stop];
            time
        };
        drop(self.hold);
        time > 0.0
    }
}

fn capture_device() -> &'static AnyClass {
    class_of(c"AVCaptureDevice")
}

pub(crate) fn permission() -> Permission {
    let class = capture_device();
    let sound = text_of_framework(c"AVMediaTypeAudio");
    // SAFETY: the class has this method, which returns an `NSInteger`.
    let status: isize = unsafe { msg_send![class, authorizationStatusForMediaType: sound] };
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
    let class = capture_device();
    let sound = text_of_framework(c"AVMediaTypeAudio");
    // SAFETY: the class copies the block and calls it once, on a queue of its own.
    unsafe {
        let _: () =
            msg_send![class, requestAccessForMediaType: sound, completionHandler: &*on_answer];
    }
}
