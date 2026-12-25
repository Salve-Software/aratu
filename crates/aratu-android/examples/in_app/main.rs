//! Runs inside an app, on a device or an emulator, the tests of what only an app can call: HTTP,
//! WebSockets, the dictionaries that tell the words of a language apart, and the system's own texts.
#![cfg(target_os = "android")]
#![expect(unsafe_code, reason = "the activity finds `android_main` by its name")]

use aratu_android::fonts::PLATFORM;
use aratu_android::{AndroidApp, Bridge, MainEvent, PollEvent, net, with_activity};
use aratu_fonts::FindBreaks;
use aratu_scene::Rgba;
use aratu_text::{TextStyle, TextSystem};
use jni::objects::JValue;
use jni::{Env, jni_sig, jni_str};

#[unsafe(no_mangle)]
extern "Rust" fn android_main(app: AndroidApp) {
    let bridge = Bridge::connect(&app, || (), |_| ()).expect("an `AratuActivity`");
    let tests = std::thread::spawn(|| {
        let report = |name| println!("  {name}");
        aratu_net::request_cases!(cases_in_order(net::send, report));
        aratu_net::socket_cases!(cases_in_order(net::websocket::connect, report));
        a_line_without_spaces_may_break_between_its_words();
        words_without_spaces_are_told_apart();
        a_row_is_as_tall_as_the_systems();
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

fn font_height(env: &mut Env, size: f32) -> jni::errors::Result<i32> {
    let paint = env.new_object(jni_str!("android/graphics/Paint"), jni_sig!("()V"), &[])?;
    let size = [JValue::Float(size)];
    env.call_method(&paint, jni_str!("setTextSize"), jni_sig!("(F)V"), &size)?;
    let metrics = jni_sig!("()Landroid/graphics/Paint$FontMetricsInt;");
    let metrics = env.call_method(&paint, jni_str!("getFontMetricsInt"), metrics, &[])?;
    let metrics = metrics.l()?;
    let ascent = env.get_field(&metrics, jni_str!("ascent"), jni_sig!("I"))?;
    let descent = env.get_field(&metrics, jni_str!("descent"), jni_sig!("I"))?;
    Ok(descent.i()? - ascent.i()?)
}

fn a_row_is_as_tall_as_the_systems() {
    let mut system = TextSystem::new().with_platform(PLATFORM);
    for scale in [2.0, 2.625, 3.5] {
        system.set_scale(scale);
        for size in [10.0, 11.0, 12.0, 14.0, 17.0, 34.0] {
            let row = system.line_height(TextStyle::new(size, Rgba::BLACK)) * scale;
            let wanted = with_activity(|env, _| font_height(env, size * scale));
            assert_eq!(Some(row.round() as i32), wanted, "{size} at {scale}");
        }
    }
    println!("  a row is as tall as the system's");
}
