//! What an `NSError` of a player means for an app.

use objc2::msg_send;
use objc2::rc::Retained;
use objc2_foundation::{NSError, NSString};

use crate::event::{Error, Event};

const UNDERLYING: &str = "NSUnderlyingError";
const OF_ADDRESSES: &str = "NSURLErrorDomain";
const OF_MEDIA: &str = "AVFoundationErrorDomain";
const OF_THE_SYSTEM: &str = "NSOSStatusErrorDomain";
const SERVICES_WERE_RESET: isize = -11_819;

pub(super) fn event_of(error: Option<&NSError>) -> Event {
    let Some(error) = error else {
        return Event::Failed(Error::Failed("the system does not say why".into()));
    };
    if is_of(error, OF_MEDIA) && error.code() == SERVICES_WERE_RESET {
        return Event::ServerDied;
    }
    let known = known_error(error);
    let message = || {
        let (domain, code) = (error.domain(), error.code());
        Error::Failed(format!(
            "{} ({domain} {code})",
            error.localizedDescription()
        ))
    };
    Event::Failed(known.unwrap_or_else(message))
}

fn is_of(error: &NSError, domain: &str) -> bool {
    error.domain().to_string() == domain
}

fn known_error(error: &NSError) -> Option<Error> {
    let own = if is_of(error, OF_ADDRESSES) {
        of_address(error.code())
    } else if is_of(error, OF_MEDIA) {
        of_media(error.code())
    } else if is_of(error, OF_THE_SYSTEM) {
        of_the_system(error.code())
    } else {
        None
    };
    let beneath = underlying(error).and_then(|error| known_error(&error));
    beneath.or(own)
}

fn underlying(error: &NSError) -> Option<Retained<NSError>> {
    let information = error.userInfo();
    let key = NSString::from_str(UNDERLYING);
    // SAFETY: the dictionary has an error under this key, or nothing.
    unsafe { msg_send![&*information, objectForKey: &*key] }
}

fn of_address(code: isize) -> Option<Error> {
    match code {
        -1001 | -1003 | -1004 | -1005 | -1006 | -1009 | -1018 | -1020 => Some(Error::Unreachable),
        -1100 | -1102 => Some(Error::NotFound),
        _ => None,
    }
}

fn of_media(code: isize) -> Option<Error> {
    let is_no_media = matches!(
        code,
        -11_821 | -11_828 | -11_829 | -11_833 | -11_849 | -11_853
    );
    is_no_media.then_some(Error::Unsupported)
}

// Those of Core Audio are four letters.
fn of_the_system(code: isize) -> Option<Error> {
    const NO_SUCH_FILE: isize = -17_913;
    let letters = u32::try_from(code).unwrap_or_default().to_be_bytes();
    match &letters {
        b"typ?" | b"fmt?" | b"dta?" => Some(Error::Unsupported),
        _ => (code == NO_SUCH_FILE).then_some(Error::NotFound),
    }
}
