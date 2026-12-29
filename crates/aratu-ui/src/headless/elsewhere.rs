//! The clock and the servers of a test, on the threads where its app makes pictures.

use std::any::Any;
use std::sync::Once;
use std::time::Instant;

use super::Headless;
use crate::images::{Carried, carry_to_pictures};
use crate::net::server;
use crate::{clock, locale};

struct Ends;

impl Drop for Ends {
    fn drop(&mut self) {
        server::ask_elsewhere(None);
        clock::set_override(None);
    }
}

pub(super) fn go_along() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| carry_to_pictures(carry));
}

fn carry() -> Carried {
    if !Headless::is_running() {
        return Box::new(|| Box::new(()));
    }
    let (shown, server) = (locale::clock_of_test(), server::for_other_threads());
    Box::new(move || {
        clock::set_override(Some(Instant::now()));
        locale::set_clock_of_test_as(shown);
        server::ask_elsewhere(Some(server));
        Box::new(Ends) as Box<dyn Any>
    })
}
