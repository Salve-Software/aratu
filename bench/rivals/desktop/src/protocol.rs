//! What the runner says in the environment, and the lines and files it reads back.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::str::FromStr;
use std::time::Duration;

/// What the runner starts the app for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Interactive,
    Startup,
    Lifecycle,
    Scroll,
    Update,
    Mount,
}

#[derive(Clone, Debug)]
pub(crate) struct Settings {
    pub mode: Mode,
    pub warmup: Duration,
    pub idle: Duration,
    pub scroll: Duration,
    pub speed: f64,
    pub cooldown: Duration,
    pub update: Duration,
    pub mounts: usize,
    pub pause: Duration,
    pub hold: Duration,
    pub burn: Duration,
}

fn read<T: FromStr>(name: &str, default: T) -> T {
    let value = std::env::var(name).ok();
    value
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn seconds(name: &str, default: f64) -> Duration {
    Duration::try_from_secs_f64(read(name, default)).unwrap_or_default()
}

fn milliseconds(name: &str, default: f64) -> Duration {
    seconds_of(read(name, default) / 1_000.0)
}

fn seconds_of(seconds: f64) -> Duration {
    Duration::try_from_secs_f64(seconds).unwrap_or_default()
}

impl Settings {
    pub(crate) fn from_env() -> Self {
        let mode = match std::env::var("BENCH_MODE").as_deref() {
            Ok("startup") => Mode::Startup,
            Ok("lifecycle") => Mode::Lifecycle,
            Ok("scroll") => Mode::Scroll,
            Ok("update") => Mode::Update,
            Ok("mount") => Mode::Mount,
            _ => Mode::Interactive,
        };
        Self {
            mode,
            warmup: seconds("BENCH_WARMUP_S", 10.0),
            idle: seconds("BENCH_IDLE_S", 30.0),
            scroll: seconds("BENCH_SCROLL_S", 10.0),
            speed: read("BENCH_SCROLL_SPEED", 4_000.0),
            cooldown: seconds("BENCH_COOLDOWN_S", 10.0),
            update: seconds("BENCH_UPDATE_S", 5.0),
            mounts: read("BENCH_MOUNT_REPS", 10).max(1),
            pause: milliseconds("BENCH_MOUNT_PAUSE_MS", 400.0),
            hold: milliseconds("BENCH_HOLD_MS", 300.0),
            burn: milliseconds("BENCH_BURN_MS", 0.0),
        }
    }
}

/// Nanoseconds on the clock the runner reads.
#[expect(unsafe_code, reason = "the C library alone has this clock")]
pub(crate) fn now() -> u64 {
    const CLOCK_MONOTONIC_RAW: u32 = 4;
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock: u32) -> u64;
    }
    // SAFETY: it takes the number of a clock by value and touches no memory of ours.
    unsafe { clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW) }
}

/// The events file, and where the numbers of a run go.
pub(crate) struct Reporter {
    events: Option<File>,
    output: Option<String>,
}

impl Reporter {
    pub(crate) fn from_env() -> Self {
        let path = |name| std::env::var(name).ok().filter(|path| !path.is_empty());
        let events = path("BENCH_EVENTS_FILE");
        Self {
            events: events
                .and_then(|path| OpenOptions::new().create(true).append(true).open(path).ok()),
            output: path("BENCH_OUT_FILE"),
        }
    }

    /// Writes an event with the time it is at, and `fields` as they come in JSON.
    pub(crate) fn tell(&mut self, event: &str, at: u64, fields: &str) {
        let comma = if fields.is_empty() { "" } else { "," };
        let line = format!("{{\"event\":\"{event}\",\"ts_ns\":{at}{comma}{fields}}}\n");
        if let Some(file) = &mut self.events {
            let _ = file.write_all(line.as_bytes());
        }
        let _ = std::io::stdout().write_all(line.as_bytes());
    }

    pub(crate) fn save(&self, fields: &str) {
        if let Some(path) = &self.output {
            let _ = std::fs::write(path, format!("{{\"framework\":\"aratu\",{fields}}}"));
        }
    }
}

/// Numbers as a JSON array.
pub(crate) fn array(numbers: &[f64]) -> String {
    let mut out = String::from("[");
    for (at, number) in numbers.iter().enumerate() {
        let comma = if at == 0 { "" } else { "," };
        out.push_str(&format!("{comma}{number:.6}"));
    }
    out.push(']');
    out
}
