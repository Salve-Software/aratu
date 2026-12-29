//! The application and scene delegates.

use std::cell::RefCell;
use std::ffi::{c_char, c_int};

use block2::DynBlock;
use objc2::ffi::{class_addMethod, method_getTypeEncoding};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol, Sel};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class,
    extern_protocol, msg_send,
};
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSArray, NSData, NSString};

use super::appearance::dress;
use super::bars::RootController;
use super::drags::recognize_drags;
use super::keyboard::observe_keyboard;
use super::preferences::{observe_preferences, update_preferences};
use super::status_bar::listen_to_status_bar;
use super::view::AratuView;
use super::{Responder, VIEW};
use crate::host::{AppState, Host, ask_host, notify_host, set_host, with_host};
use crate::net::background;

const STATE_KEY: &str = "dev.aratu.state";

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

fn state_activity(saved: &[u8]) -> Retained<AnyObject> {
    let (key, data) = (NSString::from_str(STATE_KEY), NSData::with_bytes(saved));
    // SAFETY: Foundation methods with these signatures.
    unsafe {
        let information: Retained<AnyObject> =
            msg_send![class!(NSDictionary), dictionaryWithObject: &*data, forKey: &*key];
        let activity: Allocated<AnyObject> = msg_send![class!(NSUserActivity), alloc];
        let activity: Retained<AnyObject> = msg_send![activity, initWithActivityType: &*key];
        let _: () = msg_send![&*activity, setUserInfo: &*information];
        activity
    }
}

fn saved_state(session: &AnyObject) -> Option<Vec<u8>> {
    let key = NSString::from_str(STATE_KEY);
    // SAFETY: the object under the key is the `NSData` put there.
    unsafe {
        let activity: Option<Retained<AnyObject>> = msg_send![session, stateRestorationActivity];
        let information: Option<Retained<AnyObject>> = msg_send![&*activity?, userInfo];
        let data: Option<Retained<NSData>> = msg_send![&*information?, objectForKey: &*key];
        data.map(|data| data.to_vec())
    }
}

fn links_of(set: Option<&AnyObject>, are_activities: bool) -> Vec<String> {
    let Some(set) = set else {
        return Vec::new();
    };
    // SAFETY: the set holds `NSUserActivity` or `UIOpenURLContext`, by `are_activities`.
    unsafe {
        let members: Retained<NSArray<AnyObject>> = msg_send![set, allObjects];
        let link = |member: Retained<AnyObject>| {
            let url: Option<Retained<AnyObject>> = if are_activities {
                msg_send![&*member, webpageURL]
            } else {
                msg_send![&*member, URL]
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
            if let Some(saved) = saved_state(session) {
                with_host(|host| host.restore_state(&saved));
            }
            // SAFETY: `options` is a `UISceneConnectionOptions`, which has these sets.
            let (contexts, activities): (Option<Retained<AnyObject>>, Option<Retained<AnyObject>>) =
                unsafe { (msg_send![options, URLContexts], msg_send![options, userActivities]) };
            let mut links = links_of(contexts.as_deref(), false);
            links.extend(links_of(activities.as_deref(), true));
            for link in links {
                with_host(|host| host.link_opened(&link));
            }
            // SAFETY: the scene is a `UIWindowScene`, and these are UIKit methods with these
            // signatures.
            unsafe {
                let window: Allocated<AnyObject> = msg_send![class!(UIWindow), alloc];
                let window: Retained<AnyObject> = msg_send![window, initWithWindowScene: scene];
                dress(&window);
                let bounds: CGRect = msg_send![&*window, bounds];
                let view: Option<Retained<AratuView>> =
                    msg_send![AratuView::alloc(mtm), initWithFrame: bounds];
                VIEW.set(view.clone());
                if let Some(view) = &view {
                    let _: () = msg_send![&**view, setMultipleTouchEnabled: true];
                    listen_to_status_bar(view);
                    recognize_drags(view, mtm);
                }
                observe_keyboard();
                observe_preferences();
                let controller: Retained<RootController> = msg_send![RootController::class(), new];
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
            notify_host(|host| host.state_changed(AppState::Active));
        }

        #[unsafe(method(sceneWillResignActive:))]
        fn resigns(&self, _scene: &AnyObject) {
            notify_host(|host| host.state_changed(AppState::Inactive));
        }

        #[unsafe(method(sceneDidEnterBackground:))]
        fn went_away(&self, _scene: &AnyObject) {
            notify_host(|host| host.state_changed(AppState::Hidden));
        }

        #[unsafe(method(sceneWillEnterForeground:))]
        fn comes_back(&self, _scene: &AnyObject) {
            update_preferences();
            notify_host(|host| host.state_changed(AppState::Inactive));
        }

        #[unsafe(method(scene:openURLContexts:))]
        fn opens(&self, _scene: &AnyObject, contexts: &AnyObject) {
            for link in links_of(Some(contexts), false) {
                notify_host(move |host| host.link_opened(&link));
            }
        }

        #[unsafe(method(scene:continueUserActivity:))]
        fn goes_on(&self, _scene: &AnyObject, activity: &AnyObject) {
            // SAFETY: a set of one object, which is what `links_in` takes.
            let one: Option<Retained<AnyObject>> =
                unsafe { msg_send![class!(NSSet), setWithObject: activity] };
            for link in links_of(one.as_deref(), true) {
                notify_host(move |host| host.link_opened(&link));
            }
        }

        #[unsafe(method_id(stateRestorationActivityForScene:))]
        fn kept_activity(&self, _scene: &AnyObject) -> Option<Retained<AnyObject>> {
            let saved = ask_host(|host| host.save_state()).filter(|saved| !saved.is_empty());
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
            notify_host(|host| host.memory_warning());
        }

        #[unsafe(method(application:handleEventsForBackgroundURLSession:completionHandler:))]
        fn has_news_of_a_session(
            &self,
            _app: &AnyObject,
            name: &NSString,
            done: &DynBlock<dyn Fn()>,
        ) {
            background::came(name, done);
        }

        #[unsafe(method_id(application:configurationForConnectingSceneSession:options:))]
        fn scene_configuration(
            &self,
            _app: &AnyObject,
            session: &AnyObject,
            _options: &AnyObject,
        ) -> Retained<AnyObject> {
            let delegate: &AnyClass = SceneDelegate::class();
            // SAFETY: `session` is a `UISceneSession`, and these are UIKit methods with these
            // signatures.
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

/// Gives the delegate these methods of `class`, before `run`, so that a crate is told what it needs. They may
/// use nothing of their object, which is not one of `class`.
#[doc(hidden)]
pub unsafe fn add_to_delegate(class: &AnyClass, methods: &[Sel]) {
    let delegate: *const AnyClass = AppDelegate::class();
    for name in methods {
        let method = class.instance_method(*name);
        let method = method.expect("the class has each of them");
        // SAFETY: the types are those of the method, which needs nothing of the object that has it.
        unsafe {
            let types = method_getTypeEncoding(method);
            class_addMethod(delegate.cast_mut(), *name, method.implementation(), types);
        }
    }
}

/// Runs the app with a full-screen view that reports to `host`.
pub fn run(host: Box<dyn Host>) -> ! {
    set_host(Some(host));
    let _ = (SceneDelegate::class(), AratuView::class());
    let delegate = NSString::from_str(AppDelegate::class().name().to_str().unwrap_or_default());
    // SAFETY: a null `argv` is allowed when `argc` is zero, and the delegate class is registered
    // above.
    unsafe { UIApplicationMain(0, std::ptr::null_mut(), None, Some(&delegate)) };
    unreachable!("UIApplicationMain does not return")
}
