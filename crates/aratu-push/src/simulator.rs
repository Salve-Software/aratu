//! A simulator tells an app only that a message without a title came, and `aratu push` leaves what is in it.

use std::collections::BTreeMap;
use std::{env, fs};

use aratu_metal::uikit::add_to_delegate;
use block2::DynBlock;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{ClassType, define_class, sel};

use crate::{apple, phone, words};

const NEW_DATA: usize = 0;
const LEFT: &str = "aratu-push.json";

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `Methods` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "AratuPushMethodsOfSimulator"]
    struct Methods;

    impl Methods {
        #[unsafe(method(application:performFetchWithCompletionHandler:))]
        fn fetch(&self, _app: &AnyObject, done: &DynBlock<dyn Fn(usize)>) {
            let done = done.copy();
            let end = move || done.call((NEW_DATA,));
            match left_by_the_tool() {
                Some(data) => apple::ask(words::for_the_app(data), move |_| end()),
                None => phone::wake(BTreeMap::new(), end),
            }
        }
    }
);

pub(crate) fn prepare() {
    // SAFETY: the method uses nothing of its object.
    unsafe {
        let methods = [sel!(application:performFetchWithCompletionHandler:)];
        add_to_delegate(Methods::class(), &methods);
    }
}

fn left_by_the_tool() -> Option<BTreeMap<String, String>> {
    let file = env::temp_dir().join(LEFT);
    let left = fs::read(&file).ok()?;
    fs::remove_file(file).ok()?;
    serde_json::from_slice(&left).ok()
}
