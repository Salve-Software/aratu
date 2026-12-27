//! Tests that every platform must pass, run against a local server.

mod pauses;
mod requests;
mod server;
mod sockets;
mod uploads;

use std::time::Duration;

pub use pauses::*;
pub use requests::*;
pub use sockets::*;
pub use uploads::*;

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
            a_redirect_makes_a_get_of_a_post_unless_it_says_not_to
            a_redirect_without_an_end_is_an_error
            credentials_do_not_follow_a_redirect_to_another_server
            a_304_that_repeats_a_length_has_no_body
            a_compressed_body_is_decompressed
            a_compressed_body_cut_short_is_an_error
            a_range_is_requested_without_compression
            a_large_body_arrives_complete
            many_requests_run_at_once
            requests_for_one_url_do_not_wait_for_each_other
            a_cacheable_response_is_not_requested_again
            cookies_are_not_stored
            a_slow_response_times_out
            an_upload_may_take_longer_than_the_time_limit
            a_missing_server_is_unreachable
            an_invalid_url_is_rejected
            a_dropped_request_is_cancelled
            a_body_is_received_as_it_arrives
            a_connection_lost_halfway_is_an_error
            a_server_that_hangs_up_was_reached
            a_request_dropped_halfway_receives_no_more
            a_full_receiver_stops_the_server_until_it_resumes
            requests_that_pause_leave_room_for_others
            a_form_has_its_files_as_they_are_on_the_disk
            a_file_is_sent_again_after_a_redirect
            a_file_that_is_not_there_is_an_error
            a_file_written_anew_halfway_is_sent_as_it_was_or_is_an_error
            the_way_of_an_upload_is_told
            a_request_without_a_body_tells_no_way
        }
    };
}

/// Gives the cases of a WebSocket `Connector` to `cases_as_tests` or `cases_in_order`.
#[macro_export]
macro_rules! socket_cases {
    ($each:ident $subject:tt) => {
        $crate::$each! { $subject
            messages_arrive_whole_and_in_order
            the_server_receives_the_headers_of_a_socket
            a_ping_is_answered
            a_socket_the_server_closes_ends_without_an_error
            a_socket_whose_connection_is_lost_ends_with_an_error
            a_dropped_socket_is_closed
            a_server_that_refuses_a_socket_is_an_error
            a_socket_to_a_missing_server_is_unreachable
            a_socket_to_an_invalid_url_is_rejected
            a_silent_socket_stays_open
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
