//! The player of macOS itself, with sounds that are silent. It has no harness because the system tells of
//! its players on the main thread.
#![cfg_attr(
    target_os = "macos",
    expect(unsafe_code, reason = "AVFoundation is Objective-C")
)]

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    let cases: [(&str, fn()); 10] = [
        (
            "a_short_sound_is_heard_many_times_at_once",
            mac::a_short_sound_is_heard_many_times_at_once,
        ),
        (
            "a_sound_that_is_none_does_no_harm",
            mac::a_sound_that_is_none_does_no_harm,
        ),
        ("a_sound_plays_and_ends", mac::a_sound_plays_and_ends),
        (
            "a_player_pauses_where_it_is_and_goes_elsewhere",
            mac::a_player_pauses_where_it_is_and_goes_elsewhere,
        ),
        (
            "a_player_plays_twice_as_fast",
            mac::a_player_plays_twice_as_fast,
        ),
        (
            "a_loop_goes_on_until_it_is_none",
            mac::a_loop_goes_on_until_it_is_none,
        ),
        (
            "what_is_loaded_next_is_told_by_its_number",
            mac::what_is_loaded_next_is_told_by_its_number,
        ),
        (
            "a_file_with_no_sound_in_it_is_refused",
            mac::a_file_with_no_sound_in_it_is_refused,
        ),
        (
            "a_server_that_does_not_answer_is_told",
            mac::a_server_that_does_not_answer_is_told,
        ),
        (
            "the_lock_screen_is_told_what_there_is",
            mac::the_lock_screen_is_told_what_there_is,
        ),
    ];
    for (name, case) in cases {
        case();
        println!("test {name} ... ok");
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, channel};
    use std::time::{Duration, Instant};

    use aratu_media::of_system::{
        Doing, Engine, Event, Loaded, Place, Shown, SystemEngine, Told, Voices, information_on,
        write_once,
    };
    use aratu_media::{Error, MediaSource, NowPlaying};
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSDictionary, NSString};

    const PARTS_OF_A_SECOND: u32 = 8_000;
    const LONGEST_WAIT: Duration = Duration::from_secs(10);

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFRunLoopDefaultMode: *const std::ffi::c_void;
        fn CFRunLoopRunInMode(mode: *const std::ffi::c_void, seconds: f64, once: u8) -> i32;
    }

    fn silence(seconds: f32) -> Vec<u8> {
        let samples = (seconds * PARTS_OF_A_SECOND as f32) as u32;
        let mut file = Vec::new();
        file.extend(b"RIFF");
        file.extend((36 + samples * 2).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16_u32.to_le_bytes());
        file.extend(1_u16.to_le_bytes());
        file.extend(1_u16.to_le_bytes());
        file.extend(PARTS_OF_A_SECOND.to_le_bytes());
        file.extend((PARTS_OF_A_SECOND * 2).to_le_bytes());
        file.extend(2_u16.to_le_bytes());
        file.extend(16_u16.to_le_bytes());
        file.extend(b"data");
        file.extend((samples * 2).to_le_bytes());
        file.resize(file.len() + samples as usize * 2, 0);
        file
    }

    fn file_of(bytes: &[u8]) -> Place {
        let folder = std::env::temp_dir().join(format!("aratu-apple-{}", std::process::id()));
        Place::File(write_once(bytes, &folder).expect("a file"))
    }

    fn run_loop(time: Duration) {
        // SAFETY: the mode is a constant of the system, and this is the main thread.
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, time.as_secs_f64(), 0) };
    }

    struct Stage {
        engine: Engine,
        told: Receiver<Told>,
        heard: Vec<Event>,
    }

    impl Stage {
        fn new() -> Self {
            let (sender, told) = channel();
            let engine = Engine::new(Arc::new(move |told| drop(sender.send(told))));
            Self {
                engine,
                told,
                heard: Vec::new(),
            }
        }

        fn with(bytes: &[u8]) -> Self {
            let mut stage = Self::new();
            stage.engine.open(1, &file_of(bytes));
            stage.engine.set_volume(0.0);
            stage.wait_for(|event| matches!(event, Event::Ready(_)));
            stage
        }

        fn wait_for(&mut self, is_it: impl Fn(&Event) -> bool) -> Event {
            let began = Instant::now();
            loop {
                while let Ok(Told { load, event }) = self.told.try_recv() {
                    assert_eq!(load, 1);
                    self.heard.push(event.clone());
                    if is_it(&event) {
                        return event;
                    }
                }
                assert!(began.elapsed() < LONGEST_WAIT, "only {:?}", self.heard);
                run_loop(Duration::from_millis(5));
            }
        }

        fn listen(&mut self, time: Duration) {
            let end = Instant::now() + time;
            while Instant::now() < end {
                run_loop(Duration::from_millis(5));
            }
            self.heard
                .extend(self.told.try_iter().map(|told| told.event));
        }

        fn position(&self) -> f32 {
            self.engine.position().expect("a position").as_secs_f32()
        }
    }

    pub(crate) fn a_short_sound_is_heard_many_times_at_once() {
        let mut key = Voices::new(&MediaSource::from(silence(1.5)));
        assert_eq!(key.count_playing(), 0);
        for count in 1..=8 {
            key.play(0.0);
            assert_eq!(key.count_playing(), count);
        }
        key.play(0.0);
        assert_eq!(key.count_playing(), 8, "the oldest one begins anew");
        let began = Instant::now();
        while key.count_playing() > 0 {
            assert!(began.elapsed() < LONGEST_WAIT, "they go on");
            run_loop(Duration::from_millis(50));
        }
        key.play(0.0);
        assert_eq!(key.count_playing(), 1);
    }

    pub(crate) fn a_sound_that_is_none_does_no_harm() {
        for source in [
            b"words".to_vec().into(),
            MediaSource::from("/tmp/no/such.wav"),
        ] {
            let mut sound = Voices::new(&source);
            sound.play(0.0);
            assert_eq!(sound.count_playing(), 0);
        }
    }

    pub(crate) fn a_sound_plays_and_ends() {
        let mut stage = Stage::with(&silence(0.8));
        let [
            Event::Ready(Loaded {
                duration,
                film_size,
            }),
        ] = stage.heard[..]
        else {
            panic!("ready once: {:?}", stage.heard);
        };
        assert_eq!(
            (duration, film_size),
            (Some(Duration::from_millis(800)), None)
        );
        let began = Instant::now();
        stage.engine.play(1.0);
        stage.wait_for(|event| *event == Event::Started);
        stage.wait_for(|event| *event == Event::Ended);
        let lasted = began.elapsed().as_secs_f32();
        assert!(lasted > 0.7, "{lasted}");
        stage.listen(Duration::from_millis(200));
        let ends = stage.heard.iter().filter(|event| **event == Event::Ended);
        assert_eq!(ends.count(), 1);
        assert!(!stage.heard.contains(&Event::Stopped), "{:?}", stage.heard);
        assert!(stage.position() > 0.75, "{}", stage.position());
    }

    pub(crate) fn a_player_pauses_where_it_is_and_goes_elsewhere() {
        let mut stage = Stage::with(&silence(5.0));
        stage.engine.play(1.0);
        stage.wait_for(|event| *event == Event::Started);
        stage.listen(Duration::from_millis(400));
        stage.engine.pause();
        stage.listen(Duration::from_millis(100));
        let paused = stage.position();
        assert!((0.1..4.5).contains(&paused), "{paused}");
        stage.listen(Duration::from_millis(200));
        assert_eq!(stage.position(), paused);
        assert!(!stage.heard.contains(&Event::Stopped), "the app paused it");

        stage.engine.seek(Duration::from_secs(3));
        stage.wait_for(|event| *event == Event::Sought);
        assert_eq!(stage.position(), 3.0);
    }

    pub(crate) fn a_player_plays_twice_as_fast() {
        let mut stage = Stage::with(&silence(5.0));
        stage.engine.play(2.0);
        stage.wait_for(|event| *event == Event::Started);
        stage.listen(Duration::from_millis(200));
        let (from, began) = (stage.position(), Instant::now());
        stage.listen(Duration::from_millis(600));
        let speed = (stage.position() - from) / began.elapsed().as_secs_f32();
        assert!((1.8..2.2).contains(&speed), "{speed}");
    }

    pub(crate) fn a_loop_goes_on_until_it_is_none() {
        let mut stage = Stage::with(&silence(0.4));
        stage.engine.set_looping(true);
        stage.engine.play(1.0);
        stage.wait_for(|event| *event == Event::Started);
        let mut turns = 0;
        let mut last = stage.position();
        let began = Instant::now();
        while began.elapsed() < Duration::from_millis(1_500) {
            stage.listen(Duration::from_millis(10));
            let position = stage.position();
            turns += u32::from(position < last);
            last = position;
        }
        assert!((2..=5).contains(&turns), "{turns} turns in 1.5 seconds");
        assert!(!stage.heard.contains(&Event::Stopped), "{:?}", stage.heard);
        stage.heard.clear();
        stage.engine.set_looping(false);
        stage.wait_for(|event| *event == Event::Ended);
    }

    pub(crate) fn what_is_loaded_next_is_told_by_its_number() {
        let stage = Stage::with(&silence(0.5));
        stage.engine.unload();
        stage.engine.open(2, &file_of(&silence(0.7)));
        let began = Instant::now();
        let told = loop {
            run_loop(Duration::from_millis(5));
            assert!(began.elapsed() < LONGEST_WAIT, "it is not ready");
            if let Some(told) = stage.told.try_iter().find(|told| told.load == 2) {
                break told;
            }
        };
        let Event::Ready(Loaded { duration, .. }) = told.event else {
            panic!("{told:?}");
        };
        assert_eq!(duration, Some(Duration::from_millis(700)));
    }

    fn failure_of(place: &Place) -> Error {
        let mut stage = Stage::new();
        stage.engine.open(1, place);
        match stage.wait_for(|event| matches!(event, Event::Failed(_))) {
            Event::Failed(error) => error,
            other => panic!("{other:?}"),
        }
    }

    pub(crate) fn a_file_with_no_sound_in_it_is_refused() {
        let files: [&[u8]; 4] = [
            b"RIFF is how a wave begins, and these are words",
            b"ID3 and words",
            b"\0\0\0\x20ftypisom and words",
            b"words",
        ];
        for words in files {
            assert_eq!(failure_of(&file_of(words)), Error::Unsupported);
        }
        let nowhere = PathBuf::from("/tmp/there/is/no/such.mp3");
        assert_eq!(failure_of(&Place::File(nowhere)), Error::NotFound);
    }

    pub(crate) fn a_server_that_does_not_answer_is_told() {
        let nobody = Place::Address("http://127.0.0.1:9/talk.mp3".into());
        assert_eq!(failure_of(&nobody), Error::Unreachable);
        let words = Place::Address("low tide at six".into());
        assert!(matches!(failure_of(&words), Error::Failed(_)));
    }
    fn words_of(shown: &Shown) -> Vec<String> {
        let information = information_on(shown);
        let information: &NSDictionary<NSString, AnyObject> = &information;
        let (keys, values) = information.to_vecs();
        let mut words = Vec::new();
        for (key, value) in keys.iter().zip(&values) {
            // SAFETY: each object has a description.
            let value: Retained<NSString> = unsafe { msg_send![&**value, description] };
            words.push(format!("{key}: {value}"));
        }
        words.sort();
        words
    }

    pub(crate) fn the_lock_screen_is_told_what_there_is() {
        let mut shown = Shown {
            what: Rc::new(NowPlaying::new("Low tide").artist("The Bay")),
            artwork: None,
            doing: Doing::Playing,
            position: Duration::from_millis(12_500),
            duration: Some(Duration::from_mins(3)),
            speed: 1.5,
            has_next: true,
            has_previous: false,
        };
        let playing = [
            "MPNowPlayingInfoPropertyDefaultPlaybackRate: 1.5",
            "MPNowPlayingInfoPropertyElapsedPlaybackTime: 12.5",
            "MPNowPlayingInfoPropertyPlaybackRate: 1.5",
            "artist: The Bay",
            "playbackDuration: 180",
            "title: Low tide",
        ];
        assert_eq!(words_of(&shown), playing);
        shown.doing = Doing::Paused;
        let rate = words_of(&shown)
            .into_iter()
            .find(|it| it.contains("yPlaybackRate"));
        assert_eq!(
            rate.as_deref(),
            Some("MPNowPlayingInfoPropertyPlaybackRate: 0")
        );
    }
}
