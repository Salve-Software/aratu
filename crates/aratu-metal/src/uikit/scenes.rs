//! The app as the system knows it: its scenes, what they keep, and the links that open them.

use objc2::ClassType;
use objc2::DefinedClass;
use std::cell::RefCell;
use std::ffi::{c_char, c_int};

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol};
use objc2::{MainThreadMarker, MainThreadOnly, class, define_class, extern_protocol, msg_send};
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSArray, NSString};

use super::keyboard::observe_keyboard;
use super::surface::Surface;
use super::{Responder, VIEW};
use crate::host::{Host, Standing, ask, set_host, tell, with_host};

/// `UIUserInterfaceStyleLight`.
const LIGHT: isize = 1;

/// The type of the activity a scene's state is kept in, and its key in that activity's information.
const KEPT_IN: &str = "dev.aratu.state";

extern_protocol!(
    #[allow(clippy::missing_safety_doc)]
    // SAFETY: UIKit's protocol of this name inherits from `NSObject`.
    unsafe trait UIApplicationDelegate: NSObjectProtocol + MainThreadOnly {}
);

extern_protocol!(
    #[allow(clippy::missing_safety_doc)]
    // SAFETY: UIKit's protocol of this name inherits from `NSObject`.
    unsafe trait UISceneDelegate: NSObjectProtocol + MainThreadOnly {}
);

extern_protocol!(
    #[allow(clippy::missing_safety_doc)]
    // SAFETY: UIKit's protocol of this name inherits from `UISceneDelegate`.
    unsafe trait UIWindowSceneDelegate: UISceneDelegate {}
);

/// An activity that holds `saved` for the system to keep.
fn state_activity(saved: &[u8]) -> Retained<AnyObject> {
    let key = NSString::from_str(KEPT_IN);
    // SAFETY: `NSData`, `NSDictionary` and `NSUserActivity` have these class methods and
    // initializers; the bytes are copied by `dataWithBytes:length:` before the call returns.
    unsafe {
        let data: Retained<AnyObject> =
            msg_send![class!(NSData), dataWithBytes: saved.as_ptr(), length: saved.len()];
        let information: Retained<AnyObject> =
            msg_send![class!(NSDictionary), dictionaryWithObject: &*data, forKey: &*key];
        let activity: Allocated<AnyObject> = msg_send![class!(NSUserActivity), alloc];
        let activity: Retained<AnyObject> = msg_send![activity, initWithActivityType: &*key];
        let _: () = msg_send![&*activity, setUserInfo: &*information];
        activity
    }
}

/// What the system kept for a scene session that comes back, if anything.
fn kept_state(session: &AnyObject) -> Option<Vec<u8>> {
    let key = NSString::from_str(KEPT_IN);
    // SAFETY: a `UISceneSession` has a `stateRestorationActivity`, an `NSUserActivity` has a
    // `userInfo` dictionary, and the object kept under the key is the `NSData` put there; its
    // bytes are copied while it is alive.
    unsafe {
        let activity: Option<Retained<AnyObject>> = msg_send![session, stateRestorationActivity];
        let information: Option<Retained<AnyObject>> = msg_send![&*activity?, userInfo];
        let data: Option<Retained<AnyObject>> = msg_send![&*information?, objectForKey: &*key];
        let data = data?;
        let length: usize = msg_send![&*data, length];
        let bytes: *const u8 = msg_send![&*data, bytes];
        Some(match bytes.is_null() {
            true => Vec::new(),
            false => std::slice::from_raw_parts(bytes, length).to_vec(),
        })
    }
}

/// The links in a set of `UIOpenURLContext`s, or of `NSUserActivity`s that are of web pages.
fn links_in(set: Option<&AnyObject>, are_activities: bool) -> Vec<String> {
    let Some(set) = set else {
        return Vec::new();
    };
    // SAFETY: the set is an `NSSet`, whose `allObjects` is an array of its members; the URL is in
    // the property of each kind of member that is named here, and may be missing in an activity.
    unsafe {
        let members: Retained<NSArray<AnyObject>> = msg_send![set, allObjects];
        let link = |member: Retained<AnyObject>| {
            let url: Option<Retained<AnyObject>> = match are_activities {
                true => msg_send![&*member, webpageURL],
                false => msg_send![&*member, URL],
            };
            let text: Option<Retained<NSString>> = msg_send![&*url?, absoluteString];
            text.map(|text| text.to_string())
        };
        members.iter().filter_map(link).collect()
    }
}

define_class!(
    // SAFETY: `UIResponder` may be subclassed, and `SceneDelegate` has no `Drop`.
    #[unsafe(super(Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuSceneDelegate"]
    #[ivars = RefCell<Option<Retained<AnyObject>>>]
    struct SceneDelegate;

    impl SceneDelegate {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(RefCell::new(None));
            // SAFETY: `init` is the designated initializer of `UIResponder`.
            unsafe { msg_send![super(this), init] }
        }
    }

    unsafe impl NSObjectProtocol for SceneDelegate {}

    unsafe impl UISceneDelegate for SceneDelegate {
        #[unsafe(method(scene:willConnectToSession:options:))]
        fn will_connect(&self, scene: &AnyObject, session: &AnyObject, options: &AnyObject) {
            let mtm = MainThreadMarker::from(self);
            if let Some(saved) = kept_state(session) {
                with_host(|host| host.restore(&saved));
            }
            // SAFETY: `options` is a `UISceneConnectionOptions`, which has these sets.
            let (contexts, activities): (Option<Retained<AnyObject>>, Option<Retained<AnyObject>>) =
                unsafe { (msg_send![options, URLContexts], msg_send![options, userActivities]) };
            let mut links = links_in(contexts.as_deref(), false);
            links.extend(links_in(activities.as_deref(), true));
            for link in links {
                with_host(|host| host.opened(&link));
            }
            // SAFETY: UIKit connects a `UIWindowScene` here, which is what
            // `initWithWindowScene:` takes; the other calls are plain UIKit setters and
            // getters with these signatures, on objects created just above.
            unsafe {
                let window: Allocated<AnyObject> = msg_send![class!(UIWindow), alloc];
                let window: Retained<AnyObject> = msg_send![window, initWithWindowScene: scene];
                let mut has_dark = false;
                with_host(|host| has_dark = host.has_dark());
                if !has_dark {
                    let _: () = msg_send![&*window, setOverrideUserInterfaceStyle: LIGHT];
                }
                let bounds: CGRect = msg_send![&*window, bounds];
                let view: Option<Retained<Surface>> =
                    msg_send![Surface::alloc(mtm), initWithFrame: bounds];
                VIEW.set(view.clone());
                if let Some(view) = &view {
                    let _: () = msg_send![&**view, setMultipleTouchEnabled: true];
                    view.add_probe();
                }
                observe_keyboard();
                let controller: Retained<AnyObject> = msg_send![class!(UIViewController), new];
                let _: () = msg_send![&*controller, setView: view.as_deref()];
                let _: () = msg_send![&*window, setRootViewController: &*controller];
                let _: () = msg_send![&*window, makeKeyAndVisible];
                self.ivars().replace(Some(window));
            }
        }
    }

    unsafe impl UIWindowSceneDelegate for SceneDelegate {}

    impl SceneDelegate {
        #[unsafe(method(sceneDidBecomeActive:))]
        fn became_active(&self, _scene: &AnyObject) {
            tell(|host| host.stands(Standing::Active));
        }

        #[unsafe(method(sceneWillResignActive:))]
        fn resigns(&self, _scene: &AnyObject) {
            tell(|host| host.stands(Standing::Inactive));
        }

        #[unsafe(method(sceneDidEnterBackground:))]
        fn went_away(&self, _scene: &AnyObject) {
            tell(|host| host.stands(Standing::Hidden));
        }

        #[unsafe(method(sceneWillEnterForeground:))]
        fn comes_back(&self, _scene: &AnyObject) {
            tell(|host| host.stands(Standing::Inactive));
        }

        #[unsafe(method(scene:openURLContexts:))]
        fn opens(&self, _scene: &AnyObject, contexts: &AnyObject) {
            for link in links_in(Some(contexts), false) {
                tell(move |host| host.opened(&link));
            }
        }

        #[unsafe(method(scene:continueUserActivity:))]
        fn goes_on(&self, _scene: &AnyObject, activity: &AnyObject) {
            // SAFETY: a set of one object, which is what `links_in` takes.
            let one: Option<Retained<AnyObject>> =
                unsafe { msg_send![class!(NSSet), setWithObject: activity] };
            for link in links_in(one.as_deref(), true) {
                tell(move |host| host.opened(&link));
            }
        }

        #[unsafe(method_id(stateRestorationActivityForScene:))]
        fn kept_activity(&self, _scene: &AnyObject) -> Option<Retained<AnyObject>> {
            let saved = ask(|host| host.save()).filter(|saved| !saved.is_empty());
            saved.map(|saved| state_activity(&saved))
        }
    }
);

define_class!(
    // SAFETY: `UIResponder` may be subclassed, and `AppDelegate` has no `Drop`.
    #[unsafe(super(Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuAppDelegate"]
    struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl UIApplicationDelegate for AppDelegate {
        #[unsafe(method(application:didFinishLaunchingWithOptions:))]
        fn did_finish_launching(&self, _app: &AnyObject, _options: Option<&AnyObject>) -> bool {
            true
        }

        #[unsafe(method(applicationDidReceiveMemoryWarning:))]
        fn short_of_memory(&self, _app: &AnyObject) {
            tell(|host| host.short_of_memory());
        }

        #[unsafe(method_id(application:configurationForConnectingSceneSession:options:))]
        fn scene_configuration(
            &self,
            _app: &AnyObject,
            session: &AnyObject,
            _options: &AnyObject,
        ) -> Retained<AnyObject> {
            let delegate: &AnyClass = SceneDelegate::class();
            // SAFETY: `session` is the `UISceneSession` being connected, which has a `role`;
            // `UISceneConfiguration` has this initializer and a `delegateClass` setter.
            unsafe {
                let role: Retained<AnyObject> = msg_send![session, role];
                let configuration: Allocated<AnyObject> =
                    msg_send![class!(UISceneConfiguration), alloc];
                let configuration: Retained<AnyObject> = msg_send![
                    configuration,
                    initWithName: &*NSString::from_str("Default"),
                    sessionRole: &*role
                ];
                let _: () = msg_send![&*configuration, setDelegateClass: delegate];
                configuration
            }
        }
    }
);

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    fn UIApplicationMain(
        argc: c_int,
        argv: *mut *mut c_char,
        principal: Option<&NSString>,
        delegate: Option<&NSString>,
    ) -> c_int;
}

/// Starts the app with one full-screen view that reports to `host`; it never returns.
pub fn run(host: Box<dyn Host>) -> ! {
    set_host(Some(host));
    let _ = (SceneDelegate::class(), Surface::class());
    let delegate = NSString::from_str(AppDelegate::class().name().to_str().unwrap_or_default());
    // SAFETY: a null argument vector with a count of zero is accepted, and the delegate
    // class was registered by `AppDelegate::class()` above.
    unsafe { UIApplicationMain(0, std::ptr::null_mut(), None, Some(&delegate)) };
    unreachable!("UIApplicationMain does not return")
}
