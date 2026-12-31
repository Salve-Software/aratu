//! Reads where in the code each line of a crash report is, as Android and Apple write them:
//! `#03 pc 00000000001c3f80  /data/app/…/base.apk!libmail.so (offset 0x4000) (BuildId: 5f0c…)`,
//! `3   mail   0x0000000102b4c3f4 0x102b00000 + 312308`, and the JSON of an `.ips` file.

use anyhow::Result;
use serde::Deserialize;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) frame: u32,
    pub(super) image: String,
    pub(super) offset: u64,
    pub(super) build_id: Option<String>,
}

pub(super) struct Line {
    pub(super) text: String,
    pub(super) place: Option<Place>,
}

pub(super) fn read(report: &str) -> Result<Vec<Line>> {
    if let Some((_summary, rest)) = report.split_once('\n')
        && report.starts_with('{')
    {
        return Ok(serde_json::from_str::<AppleReport>(rest)?.into_lines());
    }
    let lines = report.lines().map(|line| Line {
        text: line.trim_end().to_owned(),
        place: android_place(line).or_else(|| apple_place(line)),
    });
    Ok(lines.collect())
}

fn android_place(line: &str) -> Option<Place> {
    let mut words = line
        .split_whitespace()
        .skip_while(|word| !word.starts_with('#'));
    let frame = words.next()?[1..].parse().ok()?;
    words.next().filter(|word| *word == "pc")?;
    let offset = u64::from_str_radix(words.next()?, 16).ok()?;
    let image = words.next()?.rsplit(['/', '!']).next()?;
    let (_, build_id) = line.split_once("(BuildId: ").unzip();
    Some(Place {
        frame,
        image: image.to_owned(),
        offset,
        build_id: build_id.and_then(|id| Some(id.split_once(')')?.0.to_owned())),
    })
}

fn apple_place(line: &str) -> Option<Place> {
    let (before, offset) = line.trim_end().rsplit_once(" + ")?;
    let mut words = before.split_whitespace();
    let frame = words.next()?.parse().ok()?;
    let image = words.next()?;
    words.next()?.strip_prefix("0x")?;
    words.next()?.strip_prefix("0x")?;
    Some(Place {
        frame,
        image: image.to_owned(),
        offset: offset.parse().ok()?,
        build_id: None,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppleReport {
    exception: Option<Exception>,
    threads: Vec<Thread>,
    used_images: Vec<Image>,
}

#[derive(Deserialize)]
struct Exception {
    #[serde(rename = "type")]
    kind: String,
    signal: Option<String>,
}

#[derive(Deserialize)]
struct Thread {
    #[serde(default)]
    triggered: bool,
    name: Option<String>,
    frames: Vec<Frame>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Frame {
    image_offset: u64,
    image_index: usize,
    symbol: Option<String>,
}

#[derive(Deserialize)]
struct Image {
    name: Option<String>,
    uuid: Option<String>,
}

impl AppleReport {
    fn into_lines(self) -> Vec<Line> {
        let plain = |text: String| Line { text, place: None };
        let mut lines = Vec::new();
        if let Some(Exception { kind, signal }) = self.exception {
            lines.push(plain(format!(
                "{kind} {}",
                signal.map_or_else(String::new, |signal| format!("({signal})"))
            )));
        }
        for (index, thread) in self.threads.into_iter().enumerate() {
            if !thread.triggered {
                continue;
            }
            let name = thread.name.unwrap_or_default();
            lines.push(plain(format!("Thread {index} crashed: {name}")));
            for (index, frame) in thread.frames.into_iter().enumerate() {
                let image = self.used_images.get(frame.image_index);
                let name = image.and_then(|image| image.name.clone());
                let name = name.unwrap_or_else(|| "???".into());
                let symbol = frame.symbol.unwrap_or_default();
                let offset = frame.image_offset;
                lines.push(Line {
                    text: format!("{index:<3} {name:<24} + {offset:<10} {symbol}"),
                    place: Some(Place {
                        frame: index as u32,
                        image: name,
                        offset,
                        build_id: image.and_then(|image| image.uuid.clone()),
                    }),
                });
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(report: &str) -> Vec<Place> {
        let lines = read(report).expect("a report").into_iter();
        lines.filter_map(|line| line.place).collect()
    }

    #[test]
    fn a_tombstone_tells_the_library_inside_of_the_apk_and_its_build() {
        let report = "\
backtrace:
      #00 pc 000000000005e9f8  /apex/com.android.runtime/lib64/bionic/libc.so (abort+168) (BuildId: ab12)
      #01 pc 00000000001c3f80  /data/app/~~a==/dev.aratu.mail-b==/base.apk!libmail.so (offset 0x4000) (BuildId: 5f0c)
";
        let places = places(report);
        assert_eq!(places.len(), 2);
        assert_eq!(
            places[1],
            Place {
                frame: 1,
                image: "libmail.so".into(),
                offset: 0x1c3f80,
                build_id: Some("5f0c".into())
            }
        );
    }

    #[test]
    fn a_line_of_logcat_can_have_anything_before_the_place() {
        let line = "12-23 08:00:01.2 F DEBUG   :     #04 pc 0000000000001a2c  libmail.so";
        let place = &places(line)[0];
        assert_eq!((place.image.as_str(), place.offset), ("libmail.so", 0x1a2c));
    }

    #[test]
    fn what_an_app_hears_of_its_crash_is_read() {
        let report = "\
1.4.0 (37) on Android 17, 2026-12-30T22:10:05.000Z, 2.1 s after it opened
panicked at src/harbor.rs:12:5: no harbor is that deep
#00 pc 000000000020728b  libboats.so (BuildId: 5350ff)
#01 pc 000000000001bfb7  libdispatch.dylib
";
        let lines = read(report).expect("a report");
        let has_place: Vec<bool> = lines.iter().map(|line| line.place.is_some()).collect();
        assert_eq!(has_place, [false, false, true, true]);
    }

    #[test]
    fn a_report_of_apple_tells_the_thread_that_crashed() {
        let report = r#"{"app_name":"mail","bug_type":"309"}
{
  "exception": { "type": "EXC_CRASH", "signal": "SIGABRT" },
  "threads": [
    { "frames": [{ "imageOffset": 1, "imageIndex": 0 }] },
    { "triggered": true, "name": "main", "frames": [
      { "imageOffset": 38020, "imageIndex": 1, "symbol": "__pthread_kill" },
      { "imageOffset": 312308, "imageIndex": 0 }
    ] }
  ],
  "usedImages": [
    { "name": "mail", "uuid": "0F-1C", "base": 4343201792 },
    { "name": "libsystem_kernel.dylib", "uuid": "AA-BB", "base": 6821650432 }
  ]
}"#;
        let lines = read(report).expect("a report");
        assert_eq!(lines[0].text, "EXC_CRASH (SIGABRT)");
        assert_eq!(lines[1].text, "Thread 1 crashed: main");
        assert_eq!(lines.len(), 4, "only that thread");
        assert!(lines[2].text.ends_with("__pthread_kill"));
        let place = lines[3].place.as_ref().expect("a place");
        assert_eq!((place.image.as_str(), place.offset), ("mail", 312_308));
        assert_eq!(place.build_id.as_deref(), Some("0F-1C"));
    }

    #[test]
    fn the_older_text_of_apple_is_read_too() {
        let line = "3   mail                 \t0x0000000102b4c3f4 0x102b00000 + 312308";
        let place = &places(line)[0];
        assert_eq!((place.image.as_str(), place.offset), ("mail", 312_308));
        assert!(places("Date/Time: 2026-12-23 08:00 + 1").is_empty());
    }
}
