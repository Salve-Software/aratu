//! What the user lets the app do, in one form for every service.

use std::cell::Cell;
use std::thread::LocalKey;

use aratu_ui::{
    AppState, Headless, ReplySender, Signal, app_state, effect, reply, signal, unowned,
};

use crate::platform;

/// Whether the user lets the app use a service.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Permission {
    /// The system asks the user on the next request.
    #[default]
    Undecided,
    Granted,
    /// The system does not ask again: only the user can change it, in the settings.
    Denied,
}

impl Permission {
    pub fn is_granted(self) -> bool {
        self == Self::Granted
    }
}

/// Shows the page of the app in the settings, where the user can change its permissions.
pub fn open_settings() {
    if !Headless::is_running() {
        platform::open_settings();
    }
}

thread_local! {
    static TEST_ANSWER: Cell<Permission> = const { Cell::new(Permission::Denied) };
}

/// Sets the answer to every permission request of this thread in a headless app, for tests. It
/// starts as `Denied`.
pub fn answer_requests_with(answer: Permission) {
    TEST_ANSWER.set(answer);
}

/// The permission of one service, for the crate that has it to keep in a thread local.
#[doc(hidden)]
pub struct ServicePermission {
    read: fn() -> Permission,
    request: fn(ReplySender<()>),
    signal: Cell<Option<Signal<Permission>>>,
}

impl ServicePermission {
    pub const fn new(read: fn() -> Permission, request: fn(ReplySender<()>)) -> Self {
        Self {
            read,
            request,
            signal: Cell::new(None),
        }
    }

    fn signal(&self) -> Signal<Permission> {
        if let Some(signal) = self.signal.get() {
            return signal;
        }
        let current = unowned(|| signal(Permission::Undecided));
        self.signal.set(Some(current));
        if !Headless::is_running() {
            follow_settings(current, self.read);
        }
        current
    }

    /// Returns the permission. Reactive.
    pub fn get(&self) -> Permission {
        self.signal().get()
    }
}

fn follow_settings(current: Signal<Permission>, read: fn() -> Permission) {
    unowned(|| {
        effect(move || {
            if app_state() == AppState::Active {
                current.set(read());
            }
        });
    });
}

/// Asks the user for a permission that is undecided, and returns what it is afterwards.
#[doc(hidden)]
pub async fn request_permission(service: &'static LocalKey<ServicePermission>) -> Permission {
    let (signal, read, request) =
        service.with(|service| (service.signal(), service.read, service.request));
    let answer = if Headless::is_running() {
        TEST_ANSWER.get()
    } else {
        let (sender, answered) = reply();
        request(sender);
        answered.await;
        read()
    };
    signal.set(answer);
    answer
}
