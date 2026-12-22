//! The root element, and its replacement when the code of the app is reloaded.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};

use aratu_reactive::{Scope, scope};
use aratu_scene::{Rgba, Scene};
use aratu_shell::Config;

use crate::host::{access, mounting};
use crate::{Element, animation, column, saved, text};

pub(crate) type Build = Box<dyn FnOnce() -> Element>;

pub(crate) struct NewVersion {
    pub(crate) config: Config,
    pub(crate) build: Build,
}

thread_local! {
    static IS_RELOADING: Cell<bool> = const { Cell::new(false) };
    static NEW_VERSION: RefCell<Option<NewVersion>> = const { RefCell::new(None) };
}

/// Calls the entry point of a new version of the running app. The call to `run` in it replaces the
/// root element, instead of opening a window. Values of `saved` signals and stacks are kept.
pub fn reload<R>(entry: impl FnOnce() -> R) -> Result<R, String> {
    IS_RELOADING.set(true);
    let result = catch_unwind(AssertUnwindSafe(entry));
    IS_RELOADING.set(false);
    result.map_err(|panic| message_of(&*panic))
}

pub(crate) fn is_reloading() -> bool {
    IS_RELOADING.get()
}

pub(crate) fn set_new_version(config: Config, build: Build) {
    NEW_VERSION.set(Some(NewVersion { config, build }));
}

pub(crate) fn take_new_version() -> Option<NewVersion> {
    NEW_VERSION.take()
}

fn message_of(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().map(|text| (*text).to_owned());
    text.or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "the app panicked".into())
}

pub(crate) struct Root(Scope);

impl Root {
    pub(crate) fn mount(scene: &mut Scene, build: impl FnOnce() -> Element) -> Self {
        let (scope, ()) = scope(|| mounting::mount(scene, build()));
        Self(scope)
    }

    pub(crate) fn replace(&mut self, scene: &mut Scene, build: Build) {
        saved::restore(&saved::save());
        let (scope, ()) = scope(|| ());
        let Ok(element) = catch_unwind(AssertUnwindSafe(|| scope.run(build))) else {
            return scope.dispose();
        };
        self.unmount(scene);
        self.0 = scope;
        let mount = || scope.run(|| mounting::mount_root(scene, element));
        if let Err(panic) = catch_unwind(AssertUnwindSafe(mount)) {
            self.unmount(scene);
            let message = message_of(&*panic);
            *self = Self::mount(scene, || panic_screen(message));
        }
        access::announce_screen();
    }

    fn unmount(&self, scene: &mut Scene) {
        self.0.dispose();
        animation::reset();
        mounting::clear(scene);
    }
}

fn panic_screen(message: String) -> Element {
    column()
        .fill()
        .center()
        .padding(24.0)
        .background(Rgba::hex(0x7f1d1d))
        .child(text(message).color(Rgba::WHITE))
}
