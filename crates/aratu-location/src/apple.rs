//! `CLLocationManager`, which tells its delegate on the main thread.

use std::cell::{Cell, RefCell};

use aratu_system::{Permission, load_system_framework};
use aratu_ui::{Moment, ReplySender, Sender};
use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{AnyThread, DefinedClass, class, define_class, msg_send};
use objc2_foundation::{NSArray, NSError};

use crate::news::Told;
use crate::{Accuracy, Error, Place, Position};

const UNDECIDED: i32 = 0;
const FIRST_GRANTED: i32 = 3;

const FULL_ACCURACY: isize = 0;
const BEST: f64 = -1.0;
const ROUGH_METERS: f64 = 1_000.0;
const ROUGH_STEP_METERS: f64 = 100.0;

const NOT_KNOWN_YET: isize = 0;
const DENIED: isize = 1;

#[repr(C)]
struct Coordinate {
    latitude: f64,
    longitude: f64,
}

// SAFETY: it has the fields of `CLLocationCoordinate2D`.
unsafe impl Encode for Coordinate {
    const ENCODING: Encoding =
        Encoding::Struct("CLLocationCoordinate2D", &[f64::ENCODING, f64::ENCODING]);
}

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `Follower` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "AratuLocationFollower"]
    #[ivars = Sender<Told>]
    struct Follower;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for Follower {}

    impl Follower {
        #[unsafe(method(locationManager:didUpdateLocations:))]
        fn moved(&self, _manager: &AnyObject, locations: &NSArray<AnyObject>) {
            if let Some(position) = locations.lastObject().and_then(|it| position_of(&it)) {
                self.ivars().send(Ok(position));
            }
        }

        #[unsafe(method(locationManager:didFailWithError:))]
        fn failed(&self, _manager: &AnyObject, error: &NSError) {
            match error.code() {
                NOT_KNOWN_YET => {}
                DENIED => self.ivars().send(Err(Error::NotAllowed)),
                _ => self.ivars().send(Err(Error::NotFound)),
            }
        }
    }
);

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `Asker` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "AratuLocationAsker"]
    #[ivars = Cell<Option<ReplySender<()>>>]
    struct Asker;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for Asker {}

    impl Asker {
        #[unsafe(method(locationManagerDidChangeAuthorization:))]
        fn decided(&self, _manager: &AnyObject) {
            if status() != UNDECIDED
                && let Some(sender) = self.ivars().take()
            {
                sender.send(());
            }
        }
    }
);

fn position_of(location: &AnyObject) -> Option<Position> {
    // SAFETY: a `CLLocation` has these properties.
    let (coordinate, [accuracy, altitude, altitude_accuracy, speed, course]) = unsafe {
        let coordinate: Coordinate = msg_send![location, coordinate];
        let numbers: [f64; 5] = [
            msg_send![location, horizontalAccuracy],
            msg_send![location, altitude],
            msg_send![location, verticalAccuracy],
            msg_send![location, speed],
            msg_send![location, course],
        ];
        (coordinate, numbers)
    };
    // SAFETY: as above, and a date has its seconds since 1970.
    let seconds: f64 = unsafe {
        let time: Retained<AnyObject> = msg_send![location, timestamp];
        msg_send![&*time, timeIntervalSince1970]
    };
    let if_known = |number: f64| (number >= 0.0).then_some(number);
    Some(Position {
        place: Place::new(coordinate.latitude, coordinate.longitude),
        accuracy: if_known(accuracy)?,
        altitude: if_known(altitude_accuracy).map(|_| altitude),
        speed: if_known(speed),
        course: if_known(course),
        time: Moment::from_unix_millis((seconds * 1000.0) as i64),
    })
}

fn manager() -> Retained<AnyObject> {
    load_system_framework("CoreLocation");
    // SAFETY: the class comes with its framework, and needs nothing to start with.
    unsafe { msg_send![class!(CLLocationManager), new] }
}

fn status() -> i32 {
    load_system_framework("CoreLocation");
    // SAFETY: the class has this method, which is faster than a manager by its own.
    unsafe { msg_send![class!(CLLocationManager), authorizationStatus] }
}

// A manager does not keep its delegate.
pub(crate) struct Updates {
    pub(crate) can_be_exact: bool,
    manager: Retained<AnyObject>,
    _follower: Retained<Follower>,
}

impl Updates {
    pub(crate) fn start(accuracy: Accuracy, teller: Sender<Told>) -> Self {
        let manager = manager();
        let follower = Follower::alloc().set_ivars(teller);
        let (meters, step) = match accuracy {
            Accuracy::Rough => (ROUGH_METERS, ROUGH_STEP_METERS),
            Accuracy::Exact => (BEST, BEST),
        };
        // SAFETY: the class has these methods, and a step of -1 is for all steps.
        let (follower, allowed) = unsafe {
            let follower: Retained<Follower> = msg_send![super(follower), init];
            let _: () = msg_send![&*manager, setDelegate: &*follower];
            let _: () = msg_send![&*manager, setDesiredAccuracy: meters];
            let _: () = msg_send![&*manager, setDistanceFilter: step];
            let _: () = msg_send![&*manager, setPausesLocationUpdatesAutomatically: false];
            let _: () = msg_send![&*manager, startUpdatingLocation];
            let allowed: isize = msg_send![&*manager, accuracyAuthorization];
            (follower, allowed)
        };
        Self {
            can_be_exact: allowed == FULL_ACCURACY,
            manager,
            _follower: follower,
        }
    }
}

impl Drop for Updates {
    fn drop(&mut self) {
        // SAFETY: the class has this method.
        let _: () = unsafe { msg_send![&*self.manager, stopUpdatingLocation] };
    }
}

pub(crate) fn permission() -> Permission {
    match status() {
        UNDECIDED => Permission::Undecided,
        FIRST_GRANTED.. => Permission::Granted,
        _ => Permission::Denied,
    }
}

thread_local! {
    static ASKING: RefCell<Option<(Retained<AnyObject>, Retained<Asker>)>> =
        const { RefCell::new(None) };
}

// The question ends with the manager that asks it.
pub(crate) fn request_permission(sender: ReplySender<()>) {
    if status() != UNDECIDED {
        return sender.send(());
    }
    let manager = manager();
    let asker = Asker::alloc().set_ivars(Cell::new(Some(sender)));
    // SAFETY: the class has these methods.
    let asker: Retained<Asker> = unsafe {
        let asker: Retained<Asker> = msg_send![super(asker), init];
        let _: () = msg_send![&*manager, setDelegate: &*asker];
        let _: () = msg_send![&*manager, requestWhenInUseAuthorization];
        asker
    };
    ASKING.set(Some((manager, asker)));
}

pub(crate) fn is_turned_on() -> bool {
    load_system_framework("CoreLocation");
    // SAFETY: the class has this method, which may take long, so this is not the main thread.
    unsafe { msg_send![class!(CLLocationManager), locationServicesEnabled] }
}
