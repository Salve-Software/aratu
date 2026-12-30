//! What a player tells by its properties and by notifications, on any thread.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use aratu_system::text_of_framework;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::{AnyThread, DefinedClass, class, define_class, msg_send, sel};
use objc2_core_foundation::CGSize;
use objc2_foundation::{NSArray, NSError, NSNotification, NSString};

use super::failure;
use super::time::MediaTime;
use crate::event::{Event, Loaded, Tell, Told};

pub(super) const IS_READY_FOR_DISPLAY: &str = "readyForDisplay";
const IS_READY: isize = 1;
const HAS_FAILED: isize = 2;
const IS_PAUSED: isize = 0;
const IS_WAITING: isize = 1;

pub(super) struct Watched {
    player: Retained<AnyObject>,
    tell: Tell,
    load: AtomicU32,
    is_told_ready: AtomicBool,
    is_told_to_play: AtomicBool,
    is_looping: AtomicBool,
}

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `Observer` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "AratuPlayerObserver"]
    #[ivars = Watched]
    pub(super) struct Observer;

    impl Observer {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn value_changed(
            &self,
            key: Option<&NSString>,
            object: Option<&AnyObject>,
            _change: Option<&AnyObject>,
            _context: *mut c_void,
        ) {
            match key.map(ToString::to_string).as_deref() {
                Some(IS_READY_FOR_DISPLAY) => self.look_at_layer(object),
                Some("timeControlStatus") => self.look_at_time(),
                Some("currentItem.status") => self.look_at_item(),
                Some("currentItem.presentationSize") => self.look_at_size(),
                Some("currentItem") if self.ivars().is_looping.load(Ordering::Relaxed) => {
                    queue_another_turn(&self.ivars().player);
                }
                _ => {}
            }
        }

        #[unsafe(method(itemEnded:))]
        fn item_ended(&self, notification: &NSNotification) {
            if self.is_of_this_player(notification) {
                self.set_told_to_play(false);
                self.tell(Event::Ended);
            }
        }

        #[unsafe(method(itemFailed:))]
        fn item_failed(&self, notification: &NSNotification) {
            if self.is_of_this_player(notification) {
                // SAFETY: the information of this notification has an error under this key.
                let error: Option<Retained<NSError>> = unsafe {
                    let key = text_of_framework(c"AVPlayerItemFailedToPlayToEndTimeErrorKey");
                    let information = notification.userInfo();
                    information.and_then(|all| msg_send![&*all, objectForKey: key])
                };
                self.tell(failure::event_of(error.as_deref()));
            }
        }
    }
);

impl Observer {
    pub(super) fn new(player: &Retained<AnyObject>, tell: Tell) -> Retained<Self> {
        let observer = Self::alloc().set_ivars(Watched {
            player: player.clone(),
            tell,
            load: AtomicU32::new(0),
            is_told_ready: AtomicBool::new(false),
            is_told_to_play: AtomicBool::new(false),
            is_looping: AtomicBool::new(false),
        });
        // SAFETY: `init` of `NSObject`.
        let observer: Retained<Self> = unsafe { msg_send![super(observer), init] };
        let of_items = [
            (
                c"AVPlayerItemDidPlayToEndTimeNotification",
                sel!(itemEnded:),
            ),
            (
                c"AVPlayerItemFailedToPlayToEndTimeNotification",
                sel!(itemFailed:),
            ),
        ];
        for (name, selector) in of_items {
            observer.listen_to(text_of_framework(name), selector);
        }
        observer
    }

    fn listen_to(&self, name: &NSString, selector: Sel) {
        let of_any: Option<&AnyObject> = None;
        // SAFETY: the observer has the method, and leaves the center in `stop`.
        unsafe {
            let center: Retained<AnyObject> =
                msg_send![class!(NSNotificationCenter), defaultCenter];
            let _: () = msg_send![
                &*center,
                addObserver: self,
                selector: selector,
                name: name,
                object: of_any
            ];
        }
    }

    pub(super) fn stop(&self) {
        // SAFETY: the center has this method, which is right for who never listened, too.
        unsafe {
            let center: Retained<AnyObject> =
                msg_send![class!(NSNotificationCenter), defaultCenter];
            let _: () = msg_send![&*center, removeObserver: self];
        }
    }

    pub(super) fn begin_load(&self, load: u32) {
        self.ivars().load.store(load, Ordering::Relaxed);
        self.ivars().is_told_ready.store(false, Ordering::Relaxed);
    }

    pub(super) fn set_told_to_play(&self, is_told: bool) {
        self.ivars()
            .is_told_to_play
            .store(is_told, Ordering::Relaxed);
    }

    pub(super) fn set_looping(&self, is_looping: bool) {
        self.ivars().is_looping.store(is_looping, Ordering::Relaxed);
    }

    pub(super) fn tell(&self, event: Event) {
        self.teller_of(event)();
    }

    pub(super) fn teller_of(&self, event: Event) -> impl Fn() + 'static {
        let told = Told {
            load: self.ivars().load.load(Ordering::Relaxed),
            event,
        };
        let tell = self.ivars().tell.clone();
        move || tell(told.clone())
    }

    fn item(&self) -> Option<Retained<AnyObject>> {
        // SAFETY: the player has this property.
        unsafe { msg_send![&*self.ivars().player, currentItem] }
    }

    fn is_of_this_player(&self, notification: &NSNotification) -> bool {
        let own = self.item().zip(notification.object());
        own.is_some_and(|(own, object)| Retained::as_ptr(&own) == Retained::as_ptr(&object))
    }

    fn look_at_time(&self) {
        let player = &self.ivars().player;
        // SAFETY: the player has these properties.
        let (status, reason): (isize, Option<Retained<NSString>>) = unsafe {
            (
                msg_send![&**player, timeControlStatus],
                msg_send![&**player, reasonForWaitingToPlay],
            )
        };
        let of_stalls = text_of_framework(c"AVPlayerWaitingToMinimizeStallsReason");
        let needs_more = reason.is_some_and(|reason| *reason == *of_stalls);
        match status {
            IS_PAUSED if self.ivars().is_told_to_play.load(Ordering::Relaxed) => {
                if !self.is_at_end() {
                    self.tell(Event::Stopped);
                }
            }
            IS_PAUSED => {}
            IS_WAITING if needs_more => self.tell(Event::Waiting),
            IS_WAITING => {}
            _ => self.tell(Event::Started),
        }
    }

    // It is told by a notification that the item ended or failed, which comes later.
    fn is_at_end(&self) -> bool {
        let Some(item) = self.item() else {
            return true;
        };
        // SAFETY: an item has these properties, and both times are a `CMTime`.
        unsafe {
            let status: isize = msg_send![&*item, status];
            let at: MediaTime = msg_send![&*item, currentTime];
            let end: MediaTime = msg_send![&*item, duration];
            let is_over = at.to_duration() >= end.to_duration() && end.to_duration().is_some();
            status == HAS_FAILED || is_over
        }
    }

    fn look_at_item(&self) {
        let Some(item) = self.item() else { return };
        // SAFETY: an item has these properties.
        let status: isize = unsafe { msg_send![&*item, status] };
        if status == IS_READY && !self.ivars().is_told_ready.swap(true, Ordering::Relaxed) {
            // SAFETY: as above, and the time is a `CMTime`.
            let duration: MediaTime = unsafe { msg_send![&*item, duration] };
            self.tell(Event::Ready(Loaded {
                duration: duration.to_duration(),
                film_size: size_of(&item),
            }));
        } else if status == HAS_FAILED {
            // SAFETY: as above.
            let error: Option<Retained<NSError>> = unsafe { msg_send![&*item, error] };
            self.tell(failure::event_of(error.as_deref()));
        }
    }

    fn look_at_layer(&self, layer: Option<&AnyObject>) {
        // SAFETY: only the layer of a film is observed for this property.
        let is_ready = layer.is_some_and(|layer| unsafe { msg_send![layer, isReadyForDisplay] });
        if is_ready {
            self.tell(Event::FilmShown);
        }
    }

    fn look_at_size(&self) {
        if let Some(size) = self.item().and_then(|item| size_of(&item)) {
            self.tell(Event::FilmSize(size));
        }
    }
}

fn size_of(item: &AnyObject) -> Option<[f32; 2]> {
    // SAFETY: an item has this property.
    let CGSize { width, height } = unsafe { msg_send![item, presentationSize] };
    (width > 0.0 && height > 0.0).then_some([width as f32, height as f32])
}

pub(super) fn queue_another_turn(player: &AnyObject) {
    // SAFETY: the player has these methods, and a copy of an item plays the same.
    unsafe {
        let queue: Retained<NSArray<AnyObject>> = msg_send![player, items];
        let item: Option<Retained<AnyObject>> = msg_send![player, currentItem];
        if let Some(item) = item.filter(|_| queue.len() < 2) {
            let next: Retained<AnyObject> = msg_send![&*item, copy];
            let at_the_end: Option<&AnyObject> = None;
            let _: () = msg_send![player, insertItem: &*next, afterItem: at_the_end];
        }
    }
}
