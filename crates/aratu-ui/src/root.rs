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
type OnDone = Box<dyn FnOnce(Result<(), String>)>;

pub(crate) struct NewVersion {
    pub(crate) config: Config,
    pub(crate) build: Build,
    pub(crate) on_done: OnDone,
}

thread_local! {
    static IS_RELOADING: Cell<bool> = const { Cell::new(false) };
    static CODE_VERSION: Cell<u32> = const { Cell::new(0) };
    static LAST_CODE_VERSION: Cell<u32> = const { Cell::new(0) };
    static NEW_ROOT: RefCell<Option<(Config, Build)>> = const { RefCell::new(None) };
    static NEW_VERSION: RefCell<Option<NewVersion>> = const { RefCell::new(None) };
}

/// Calls the entry point of a new version of the running app, where `run` replaces the root element
/// instead of opening a window. `on_done` gets the panic of the new version, if it has one.
pub fn reload(
    entry: fn() -> Result<(), String>,
    on_done: impl FnOnce(Result<(), String>) + 'static,
) {
    IS_RELOADING.set(true);
    let result = catch_unwind(entry).unwrap_or_else(|panic| Err(message_of(&*panic)));
    IS_RELOADING.set(false);
    let new_root = NEW_ROOT.take();
    match (result, new_root) {
        (Ok(()), Some((config, build))) => NEW_VERSION.set(Some(NewVersion {
            config,
            build,
            on_done: Box::new(on_done),
        })),
        (Ok(()), None) => on_done(Err("the new version does not call `run`".into())),
        (Err(reason), _) => on_done(Err(reason)),
    }
}

/// Returns a number that changes when the code of the app is replaced. A type of the app can have
/// another layout in each version, with the same `TypeId`.
pub fn code_version() -> u32 {
    CODE_VERSION.get()
}

fn next_code_version() -> u32 {
    let next = LAST_CODE_VERSION.get() + 1;
    LAST_CODE_VERSION.set(next);
    next
}

pub(crate) fn is_reloading() -> bool {
    IS_RELOADING.get()
}

pub(crate) fn set_new_root(config: Config, build: Build) {
    NEW_ROOT.set(Some((config, build)));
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

    pub(crate) fn replace(&mut self, scene: &mut Scene, build: Build) -> Result<(), String> {
        saved::restore(&saved::save());
        let (scope, ()) = scope(|| ());
        let current_version = CODE_VERSION.replace(next_code_version());
        let element = catch_unwind(AssertUnwindSafe(|| scope.run(build))).map_err(|panic| {
            CODE_VERSION.set(current_version);
            scope.dispose();
            message_of(&*panic)
        })?;
        self.unmount(scene);
        self.0 = scope;
        access::announce_screen();
        let mount = || scope.run(|| mounting::mount_root(scene, element));
        catch_unwind(AssertUnwindSafe(mount)).map_err(|panic| {
            let message = message_of(&*panic);
            self.unmount(scene);
            *self = Self::mount(scene, || panic_screen(message.clone()));
            message
        })
    }

    pub(crate) fn dispose(&self) {
        self.0.dispose();
    }

    pub(crate) fn unmount(&self, scene: &mut Scene) {
        self.dispose();
        access::stop_following_reads();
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
