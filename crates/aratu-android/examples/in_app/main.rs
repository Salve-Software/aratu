//! Runs inside an app, on a device or an emulator, the tests of what only an app can call: HTTP,
//! WebSockets, and the dictionaries that tell the words of a language apart.
#![cfg(target_os = "android")]
#![expect(unsafe_code, reason = "the activity finds `android_main` by its name")]

use aratu_android::fonts::PLATFORM;
use aratu_android::{AndroidApp, Bridge, MainEvent, PollEvent, net};

#[unsafe(no_mangle)]
extern "Rust" fn android_main(app: AndroidApp) {
    let bridge = Bridge::connect(&app, || (), |_| ()).expect("an `AratuActivity`");
    let tests = std::thread::spawn(|| {
        let report = |name| println!("  {name}");
        aratu_net::request_cases!(cases_in_order(net::send, report));
        aratu_net::socket_cases!(cases_in_order(net::websocket::connect, report));
        a_line_without_spaces_may_break_between_its_words();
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

fn a_line_without_spaces_may_break_between_its_words() {
    let find_breaks = PLATFORM.line_breaks.expect("a dictionary");
    let words = |line: &str| {
        let mut start = 0;
        let ends = find_breaks(line).into_iter();
        let words = ends.map(|end| line[std::mem::replace(&mut start, end)..end].to_owned());
        words.collect::<Vec<_>>()
    };
    assert_eq!(words("ภาษาไทย เป็น"), ["ภาษา", "ไทย ", "เป็น"]);
    assert_eq!(words("👍🏽 ພາສາລາວ"), ["👍🏽 ", "ພາສາ", "ລາວ"]);
    assert_eq!(words("ភាសាកំណើត"), ["ភាសា", "កំណើត"]);
    assert_eq!(words("မြန်မာဘာသာစကား"), ["မြန်မာဘာသာ", "စကား"]);
    assert!(words("").is_empty());
    println!("  a line without spaces may break between its words");
}
