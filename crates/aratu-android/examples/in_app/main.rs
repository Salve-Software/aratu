//! Runs inside an app, on a device or an emulator, the tests of what only an app can call: HTTP,
//! WebSockets, the dictionaries that tell the words of a language apart, and the system's own texts.
#![cfg(target_os = "android")]

use aratu_android::fonts::PLATFORM;
use aratu_android::{ActivityEvent, Bridge, Event, Guest, NextTurn, net, with_activity};
use aratu_fonts::FindBreaks;
use aratu_net::conformance;
use aratu_scene::{Rgba, Scene};
use aratu_text::{Ink, TextStyle, TextSystem};
use jni::objects::{JObject, JValue};
use jni::{Env, jni_sig, jni_str};

const PART_BEFORE: usize = 16 << 10;

aratu_android::on_run!(run);

struct UntilDestroyed(Bridge);

impl Guest for UntilDestroyed {
    fn take_turn(&mut self) -> NextTurn {
        let mut events = Vec::new();
        self.0.take_events(&mut events);
        if events.contains(&Event::Activity(ActivityEvent::Destroyed)) {
            NextTurn::Never
        } else {
            NextTurn::WhenCalled
        }
    }

    fn end(self: Box<Self>) {}
}

fn run() {
    let bridge = Bridge::of_this_thread().expect("an activity");
    let tests = std::thread::spawn(|| {
        let report = |name| println!("  {name}");
        aratu_net::request_cases!(cases_in_order(net::send, report));
        conformance::a_receiver_gets_its_room_and_at_most(0, net::send);
        println!("as before Android 14:");
        aratu_net::request_cases!(cases_in_order(net::send_as_before, report));
        conformance::a_receiver_gets_its_room_and_at_most(PART_BEFORE - 1, net::send_as_before);
        aratu_net::socket_cases!(cases_in_order(net::websocket::connect, report));
        a_line_without_spaces_may_break_between_its_words();
        words_without_spaces_are_told_apart();
        a_row_is_as_tall_as_the_systems();
        letters_are_as_heavy_as_the_systems();
        println!("ok");
    });
    let _ = bridge.run(Box::new(UntilDestroyed(bridge.clone())));
    drop(tests);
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

fn paint<'local>(env: &mut Env<'local>, size: f32) -> jni::errors::Result<JObject<'local>> {
    let anti_alias = [JValue::Int(1)];
    let paint = jni_str!("android/graphics/Paint");
    let paint = env.new_object(paint, jni_sig!("(I)V"), &anti_alias)?;
    let size = [JValue::Float(size)];
    env.call_method(&paint, jni_str!("setTextSize"), jni_sig!("(F)V"), &size)?;
    Ok(paint)
}

fn font_height(env: &mut Env, size: f32) -> jni::errors::Result<i32> {
    let paint = paint(env, size)?;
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

const WORD: &str = "Sage&";

fn ink(size: f32, color: Rgba) -> u32 {
    let (mut system, mut scene) = (TextSystem::new().with_platform(PLATFORM), Scene::new());
    let style = TextStyle {
        snaps_letters: true,
        ..TextStyle::new(size, color)
    };
    let (word, mut letters) = (system.paragraph(WORD, style), Vec::new());
    system.emit(&word, 0..1, 1.0, &mut scene, &mut letters);
    let texels = letters.iter().flat_map(|letter| match letter.ink {
        Ink::Mask(style) => scene.atlas.texels().rows(style.atlas.into()),
        Ink::Color(_) => panic!("a letter in colors of its own"),
    });
    texels.flatten().map(|texel| u32::from(*texel)).sum()
}

fn ink_of_the_system(env: &mut Env, size: f32, color: Rgba) -> jni::errors::Result<u32> {
    let (word, side) = (env.new_string(WORD)?, JValue::Int(240));
    let paint = paint(env, size)?;
    let [red, green, blue, alpha] = color.0;
    let color = [JValue::Int(i32::from_be_bytes([alpha, red, green, blue]))];
    env.call_method(&paint, jni_str!("setColor"), jni_sig!("(I)V"), &color)?;
    let config = env.get_static_field(
        jni_str!("android/graphics/Bitmap$Config"),
        jni_str!("ARGB_8888"),
        jni_sig!("Landroid/graphics/Bitmap$Config;"),
    )?;
    let config = config.l()?;
    let bitmap = env.call_static_method(
        jni_str!("android/graphics/Bitmap"),
        jni_str!("createBitmap"),
        jni_sig!("(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;"),
        &[side, side, JValue::Object(&config)],
    )?;
    let bitmap = bitmap.l()?;
    let canvas = jni_str!("android/graphics/Canvas");
    let of_bitmap = jni_sig!("(Landroid/graphics/Bitmap;)V");
    let canvas = env.new_object(canvas, of_bitmap, &[JValue::Object(&bitmap)])?;
    let (left, baseline) = (JValue::Float(20.0), JValue::Float(120.0));
    let drawn = [
        JValue::Object(&word),
        left,
        baseline,
        JValue::Object(&paint),
    ];
    let draws = jni_sig!("(Ljava/lang/String;FFLandroid/graphics/Paint;)V");
    env.call_method(&canvas, jni_str!("drawText"), draws, &drawn)?;
    let pixels = env.new_int_array(240 * 240)?;
    let (none, told) = (JValue::Int(0), JValue::Object(&pixels));
    let area = [told, none, side, none, none, side, side];
    env.call_method(
        &bitmap,
        jni_str!("getPixels"),
        jni_sig!("([IIIIIII)V"),
        &area,
    )?;
    let mut colors = vec![0; 240 * 240];
    pixels.get_region(env, 0, &mut colors)?;
    Ok(colors.iter().map(|color| color.cast_unsigned() >> 24).sum())
}

fn letters_are_as_heavy_as_the_systems() {
    for color in [Rgba::BLACK, Rgba::rgb(37, 99, 235), Rgba::WHITE] {
        for size in [18.0, 36.0, 60.0] {
            let wanted = with_activity(|env, _| ink_of_the_system(env, size, color));
            let share = ink(size, color) as f32 / wanted.expect("its bitmap") as f32;
            assert!((share - 1.0).abs() < 0.01, "{share} in {color:?} at {size}");
        }
    }
    println!("  letters are as heavy as the system's");
}
