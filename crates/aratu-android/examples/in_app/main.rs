//! Runs inside an app, on a device or an emulator, the tests of what only an app can call: HTTP,
//! WebSockets, and the dictionaries that tell the words of a language apart.
#![cfg(target_os = "android")]
#![expect(unsafe_code, reason = "the activity finds `android_main` by its name")]

use aratu_android::fonts::PLATFORM;
use aratu_android::{AndroidApp, Bridge, MainEvent, PollEvent, net};
use aratu_fonts::FindBreaks;

#[unsafe(no_mangle)]
extern "Rust" fn android_main(app: AndroidApp) {
    let bridge = Bridge::connect(&app, || (), |_| ()).expect("an `AratuActivity`");
    let tests = std::thread::spawn(|| {
        let report = |name| println!("  {name}");
        aratu_net::request_cases!(cases_in_order(net::send, report));
        aratu_net::socket_cases!(cases_in_order(net::websocket::connect, report));
        a_line_without_spaces_may_break_between_its_words();
        words_without_spaces_are_told_apart();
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

fn parts(text: &str, find_breaks: Option<FindBreaks>) -> Vec<&str> {
    let mut start = 0;
    let ends = find_breaks.expect("a dictionary")(text).into_iter();
    ends.map(|end| &text[std::mem::replace(&mut start, end)..end])
        .collect()
}

fn a_line_without_spaces_may_break_between_its_words() {
    let lines = |text| parts(text, PLATFORM.line_breaks);
    assert_eq!(lines("ภาษาไทย เป็น"), ["ภาษา", "ไทย ", "เป็น"]);
    assert_eq!(lines("👍🏽 ພາສາລາວ"), ["👍🏽 ", "ພາສາ", "ລາວ"]);
    assert_eq!(lines("ភាសាកំណើត"), ["ភាសា", "កំណើត"]);
    assert_eq!(lines("မြန်မာဘာသာစကား"), ["မြန်မာဘာသာ", "စကား"]);
    assert!(lines("").is_empty());
    println!("  a line without spaces may break between its words");
}

fn words_without_spaces_are_told_apart() {
    let words = |text| parts(text, PLATFORM.word_breaks);
    assert_eq!(words("ฉันชอบ 👍🏽"), ["ฉัน", "ชอบ", " ", "👍🏽"]);
    assert_eq!(words("今天天气"), ["今天", "天气"]);
    println!("  words without spaces are told apart");
}
