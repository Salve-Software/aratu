use std::fmt;
use std::time::{Duration, Instant};

/// A frame counts as late when the interval exceeds this multiple of the median.
const LATE_FACTOR: f64 = 1.5;

/// Timings of one frame, per stage, and what it sent to the GPU.
#[derive(Clone, Copy, Debug)]
pub struct FrameSample {
    pub at: Instant,
    pub acquire: Duration,
    pub update: Duration,
    pub upload: Duration,
    pub encode: Duration,
    pub present: Duration,
    pub bytes_uploaded: u64,
    pub buffer_writes: u32,
    pub draw_calls: u32,
}

impl FrameSample {
    /// The frame's work on the CPU, without the wait for vsync in `acquire`.
    pub fn work(&self) -> Duration {
        self.update + self.upload + self.encode + self.present
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Percentiles {
    pub p50: Duration,
    pub p95: Duration,
    pub p99: Duration,
    pub max: Duration,
}

impl Percentiles {
    fn of(values: &[Duration]) -> Self {
        if values.is_empty() {
            return Self::default();
        }
        let mut nanos: Vec<u64> = values.iter().map(|value| value.as_nanos() as u64).collect();
        nanos.sort_unstable();
        let at = |fraction: f64| {
            let rank = (fraction * nanos.len() as f64).ceil() as usize;
            Duration::from_nanos(nanos[rank.clamp(1, nanos.len()) - 1])
        };
        Self {
            p50: at(0.50),
            p95: at(0.95),
            p99: at(0.99),
            max: at(1.0),
        }
    }
}

/// Summary of one run: the first frame apart, and the steady state after it.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub frames: usize,
    pub wall: Duration,
    pub first_work: Duration,
    pub first_bytes: u64,
    pub work: Percentiles,
    pub interval: Percentiles,
    pub late_frames: usize,
    pub update: Percentiles,
    pub upload: Percentiles,
    pub mean_update: Duration,
    pub mean_upload: Duration,
    pub mean_encode: Duration,
    pub mean_present: Duration,
    pub mean_bytes: f64,
    pub max_bytes: u64,
    pub draw_calls: u32,
}

impl Report {
    pub fn new(samples: &[FrameSample]) -> Self {
        let Some((first, steady)) = samples.split_first() else {
            return Self::default();
        };
        let last = samples[samples.len() - 1];
        let count = steady.len().max(1) as u32;
        let mean = |stage: fn(&FrameSample) -> Duration| {
            steady.iter().map(stage).sum::<Duration>() / count
        };
        let percentiles = |stage: fn(&FrameSample) -> Duration| {
            Percentiles::of(&steady.iter().map(stage).collect::<Vec<_>>())
        };
        let intervals: Vec<Duration> = samples
            .windows(2)
            .map(|pair| pair[1].at - pair[0].at)
            .collect();
        let interval = Percentiles::of(&intervals);
        let late_frames = intervals
            .iter()
            .filter(|gap| **gap > interval.p50.mul_f64(LATE_FACTOR))
            .count();
        Self {
            frames: samples.len(),
            wall: last.at - first.at,
            first_work: first.work(),
            first_bytes: first.bytes_uploaded,
            work: percentiles(FrameSample::work),
            interval,
            late_frames,
            update: percentiles(|sample| sample.update),
            upload: percentiles(|sample| sample.upload),
            mean_update: mean(|sample| sample.update),
            mean_upload: mean(|sample| sample.upload),
            mean_encode: mean(|sample| sample.encode),
            mean_present: mean(|sample| sample.present),
            mean_bytes: steady
                .iter()
                .map(|sample| sample.bytes_uploaded as f64)
                .sum::<f64>()
                / f64::from(count),
            max_bytes: steady
                .iter()
                .map(|sample| sample.bytes_uploaded)
                .max()
                .unwrap_or(0),
            draw_calls: samples
                .iter()
                .map(|sample| sample.draw_calls)
                .max()
                .unwrap_or(0),
        }
    }

    pub fn fps(&self) -> f64 {
        if self.wall.is_zero() {
            return 0.0;
        }
        (self.frames - 1) as f64 / self.wall.as_secs_f64()
    }

    /// One line of JSON, for the benchmark scripts.
    pub fn to_json(&self) -> String {
        let us = |duration: Duration| duration.as_secs_f64() * 1e6;
        format!(
            concat!(
                "{{\"frames\":{},\"wall_ms\":{:.1},\"fps\":{:.2},",
                "\"first_work_us\":{:.1},\"first_bytes\":{},",
                "\"work_p50_us\":{:.1},\"work_p95_us\":{:.1},\"work_p99_us\":{:.1},\"work_max_us\":{:.1},",
                "\"interval_p50_us\":{:.1},\"interval_p95_us\":{:.1},\"interval_p99_us\":{:.1},\"interval_max_us\":{:.1},\"late_frames\":{},",
                "\"update_us\":{:.1},\"upload_us\":{:.1},\"encode_us\":{:.1},\"present_us\":{:.1},",
                "\"update_p99_us\":{:.1},\"upload_p99_us\":{:.1},",
                "\"mean_bytes\":{:.1},\"max_bytes\":{},\"draw_calls\":{}}}"
            ),
            self.frames,
            self.wall.as_secs_f64() * 1e3,
            self.fps(),
            us(self.first_work),
            self.first_bytes,
            us(self.work.p50),
            us(self.work.p95),
            us(self.work.p99),
            us(self.work.max),
            us(self.interval.p50),
            us(self.interval.p95),
            us(self.interval.p99),
            us(self.interval.max),
            self.late_frames,
            us(self.mean_update),
            us(self.mean_upload),
            us(self.mean_encode),
            us(self.mean_present),
            us(self.update.p99),
            us(self.upload.p99),
            self.mean_bytes,
            self.max_bytes,
            self.draw_calls,
        )
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let us = |duration: Duration| duration.as_secs_f64() * 1e6;
        let ms = |duration: Duration| duration.as_secs_f64() * 1e3;
        writeln!(
            f,
            "frames        {} in {:.2} s ({:.1} fps)",
            self.frames,
            self.wall.as_secs_f64(),
            self.fps()
        )?;
        writeln!(
            f,
            "first frame   {:.2} ms of work, {} bytes uploaded",
            ms(self.first_work),
            self.first_bytes
        )?;
        writeln!(
            f,
            "work / frame  p50 {:.0} us   p95 {:.0} us   p99 {:.0} us   max {:.0} us",
            us(self.work.p50),
            us(self.work.p95),
            us(self.work.p99),
            us(self.work.max)
        )?;
        writeln!(
            f,
            "  stages      update {:.0} us   upload {:.0} us   encode {:.0} us   present {:.0} us",
            us(self.mean_update),
            us(self.mean_upload),
            us(self.mean_encode),
            us(self.mean_present)
        )?;
        writeln!(f, "late frames   {}", self.late_frames)?;
        writeln!(
            f,
            "interval      p50 {:.2} ms   p95 {:.2} ms   p99 {:.2} ms   max {:.2} ms",
            ms(self.interval.p50),
            ms(self.interval.p95),
            ms(self.interval.p99),
            ms(self.interval.max)
        )?;
        write!(
            f,
            "upload        {:.0} bytes/frame (max {}), {} draw call(s)",
            self.mean_bytes, self.max_bytes, self.draw_calls
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(at: Instant, work_us: u64, bytes: u64) -> FrameSample {
        FrameSample {
            at,
            acquire: Duration::ZERO,
            update: Duration::from_micros(work_us),
            upload: Duration::ZERO,
            encode: Duration::ZERO,
            present: Duration::ZERO,
            bytes_uploaded: bytes,
            buffer_writes: 1,
            draw_calls: 2,
        }
    }

    #[test]
    fn the_first_frame_is_reported_apart_from_the_steady_ones() {
        let start = Instant::now();
        let samples: Vec<_> = (0..101)
            .map(|i| {
                let at = start + Duration::from_millis(10 * i);
                if i == 0 {
                    sample(at, 9_000, 3_200_000)
                } else {
                    sample(at, i, 1_024)
                }
            })
            .collect();

        let report = Report::new(&samples);

        assert_eq!(report.frames, 101);
        assert_eq!(report.first_work, Duration::from_micros(9_000));
        assert_eq!(report.first_bytes, 3_200_000);
        assert_eq!(report.work.p50, Duration::from_micros(50));
        assert_eq!(report.work.p95, Duration::from_micros(95));
        assert_eq!(report.work.p99, Duration::from_micros(99));
        assert_eq!(report.work.max, Duration::from_micros(100));
        assert_eq!(report.max_bytes, 1_024);
        assert_eq!(report.interval.p50, Duration::from_millis(10));
        assert_eq!(report.late_frames, 0);
        assert!((report.fps() - 100.0).abs() < 1e-6);
        assert_eq!(report.draw_calls, 2);
    }

    #[test]
    fn an_empty_run_reports_zeros() {
        let report = Report::new(&[]);
        assert_eq!(report.frames, 0);
        assert_eq!(report.fps(), 0.0);
    }
}
