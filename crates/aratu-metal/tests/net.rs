#![cfg(target_vendor = "apple")]

mod requests {
    aratu_net::request_cases!(cases_as_tests(aratu_metal::net::send));
}

mod sockets {
    aratu_net::socket_cases!(cases_as_tests(aratu_metal::net::websocket::connect));
}
