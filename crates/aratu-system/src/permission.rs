//! What the user lets the app do, in one form for every service.

use std::cell::Cell;
use std::thread::LocalKey;

use aratu_ui::{
    AppState, Headless, ReplySender, Signal, app_state, ask_outside, effect, fact_of_now, signal,
    unowned,
};
use serde::{Deserialize, Serialize};

use crate::{platform, test_phone};

/// Whether the user lets the app use a service.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    if Headless::is_running() {
        test_phone::open_settings();
    } else {
        platform::open_settings();
    }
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
        if Headless::is_asked() {
            return test_phone::permission_of(self);
        }
        let current = unowned(|| signal(ask(self.read)));
        self.signal.set(Some(current));
        follow_settings(current, self.read);
        current
    }

    /// Returns the permission. Reactive.
    pub fn get(&self) -> Permission {
        self.signal().get()
    }
}

fn ask(read: fn() -> Permission) -> Permission {
    fact_of_now("permission", read)
}

fn follow_settings(current: Signal<Permission>, read: fn() -> Permission) {
    let mut was_away = false;
    unowned(|| {
        effect(move || {
            if app_state() != AppState::Active {
                was_away = true;
            } else if std::mem::take(&mut was_away) {
                current.set(ask(read));
            }
        });
    });
}

/// Asks the user for a permission that is undecided, and returns what it is afterwards.
#[doc(hidden)]
pub async fn request_permission(service: &'static LocalKey<ServicePermission>) -> Permission {
    let (signal, read, request) =
        service.with(|service| (service.signal(), service.read, service.request));
    let answer = if Headless::is_asked() {
        test_phone::ask(signal.get_untracked())
    } else {
        ask_outside("permission", request).await;
        ask(read)
    };
    signal.set(answer);
    answer
}
