//! Tests that every platform must pass, run against a local server.

mod requests;
mod server;

use std::time::Duration;

pub use requests::*;

const TIMEOUT: Duration = Duration::from_secs(20);

/// Gives the cases of an HTTP `Sender` to `cases_as_tests` or `cases_in_order`.
#[macro_export]
macro_rules! request_cases {
    ($each:ident $subject:tt) => {
        $crate::$each! { $subject
            a_response_has_its_status_headers_and_body
            the_server_receives_the_request_as_written
            every_method_is_sent
            an_error_status_is_a_response
            a_redirect_is_followed
            a_compressed_body_is_decompressed
            a_large_body_arrives_complete
            many_requests_run_at_once
            a_cacheable_response_is_not_requested_again
            cookies_are_not_stored
            a_slow_response_times_out
            a_missing_server_is_unreachable
            an_invalid_url_is_rejected
            a_dropped_request_is_cancelled
            a_body_is_received_as_it_arrives
            a_connection_lost_halfway_is_an_error
            a_request_dropped_halfway_receives_no_more
        }
    };
}

/// Creates a test for each case, of the function in parentheses.
#[macro_export]
macro_rules! cases_as_tests {
    (($subject:path) $($case:ident)*) => {
        $(
            #[test]
            fn $case() {
                $crate::conformance::$case($subject);
            }
        )*
    };
}

/// Runs each case, of the function in parentheses, and tells the other one its name.
#[macro_export]
macro_rules! cases_in_order {
    (($subject:path, $on_passed:expr) $($case:ident)*) => {
        $(
            $crate::conformance::$case($subject);
            $on_passed(stringify!($case));
        )*
    };
}
