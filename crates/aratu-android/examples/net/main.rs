//! Runs in an app what whoever sends requests has to do, as only there the system has connections.
#![cfg(target_os = "android")]

use aratu_android::{AndroidApp, Bridge, MainEvent, PollEvent, net};

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let bridge = Bridge::connect(&app, || (), |_| ()).expect("an activity of ours");
    let cases = std::thread::spawn(|| {
        aratu_net::conformance::run_all(net::send, |done| println!("  {done}"));
        println!("ok");
    });
    let mut is_over = false;
    while !is_over {
        app.poll_events(None, |event| {
            is_over = matches!(event, PollEvent::Main(MainEvent::Destroy));
        });
    }
    drop((cases, bridge));
}
