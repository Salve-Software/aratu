//! The root element, and its replacement when the code of the app is reloaded.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use aratu_reactive::{Scope, describing, scope};
use aratu_scene::{Rgba, Scene};
use aratu_shell::{Config, Error};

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
    static IS_OPENING: Cell<bool> = const { Cell::new(false) };
    static IS_ASKED: Cell<bool> = const { Cell::new(false) };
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
    let (result, new_root) = ask_for_root(entry);
    let result = result.unwrap_or_else(|panic| Err(message_of(&*panic)));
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

fn ask_for_root<R>(run: impl FnOnce() -> R) -> (std::thread::Result<R>, Option<(Config, Build)>) {
    IS_ASKED.set(true);
    let result = catch_unwind(AssertUnwindSafe(run));
    IS_ASKED.set(false);
    (result, NEW_ROOT.take())
}

pub(crate) fn opened_by(run: impl FnOnce() -> Result<(), Error>) -> Result<(Config, Build), Error> {
    let (result, root) = ask_for_root(run);
    result.unwrap_or_else(|panic| resume_unwind(panic))?;
    Ok(root.expect("an app whose `run` calls `aratu::run`"))
}

// What `run` would open is dropped.
pub(crate) fn stop_before_opening(run: impl FnOnce()) {
    let (result, _) = ask_for_root(run);
    result.unwrap_or_else(|panic| resume_unwind(panic));
}

/// Returns whether the app has not shown anything yet, so that its user still sees the launch screen of
/// the system.
pub fn is_opening() -> bool {
    IS_OPENING.get()
}

pub(crate) fn open<R>(app: impl FnOnce() -> R) -> R {
    IS_OPENING.set(true);
    let opened = app();
    IS_OPENING.set(false);
    opened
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

pub(crate) fn is_asked_for() -> bool {
    IS_ASKED.get()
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
        let (scope, ()) = scope(|| mounting::mount(scene, describing(build)));
        Self(scope)
    }

    pub(crate) fn replace(&mut self, scene: &mut Scene, build: Build) -> Result<(), String> {
        saved::restore(&saved::save());
        let (scope, ()) = scope(|| ());
        let current_version = CODE_VERSION.replace(next_code_version());
        let build = || scope.run(|| describing(build));
        let element = catch_unwind(AssertUnwindSafe(build)).map_err(|panic| {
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
        clear(scene);
    }

    pub(crate) fn abandon(&self, scene: &mut Scene) {
        self.0.abandon();
        clear(scene);
    }
}

fn clear(scene: &mut Scene) {
    access::stop_following_reads();
    animation::reset();
    mounting::clear(scene);
}

fn panic_screen(message: String) -> Element {
    column()
        .fill()
        .center()
        .padding(24.0)
        .background(Rgba::hex(0x7f1d1d))
        .child(text(message).color(Rgba::WHITE))
}
