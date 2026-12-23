//! Runs the conformance tests of HTTP and WebSockets inside an app, on a device or an emulator.
#![cfg(target_os = "android")]
#![expect(unsafe_code, reason = "the activity finds `android_main` by its name")]

use aratu_android::{AndroidApp, Bridge, MainEvent, PollEvent, net};

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let bridge = Bridge::connect(&app, || (), |_| ()).expect("an `AratuActivity`");
    let tests = std::thread::spawn(|| {
        let report = |name| println!("  {name}");
        aratu_net::request_cases!(cases_in_order(net::send, report));
        aratu_net::socket_cases!(cases_in_order(net::websocket::connect, report));
        println!("ok");
    });
    let mut is_destroyed = false;
    while !is_destroyed {
        app.poll_events(None, |event| {
            is_destroyed = matches!(event, PollEvent::Main(MainEvent::Destroy));
        });
    }
    drop((tests, bridge));
}
