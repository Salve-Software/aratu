//! The rows every app of the benchmark shows, made from the same seed.

use aratu_ui::Rgba;

const SEED: u32 = 0x5EED_BEEF;
const GOLDEN: u32 = 0x9E37_79B9;

const PALETTE: [Rgba; 12] = [
    Rgba::hex(0x2563eb),
    Rgba::hex(0x0891b2),
    Rgba::hex(0x059669),
    Rgba::hex(0x16a34a),
    Rgba::hex(0xca8a04),
    Rgba::hex(0xea580c),
    Rgba::hex(0xdc2626),
    Rgba::hex(0xdb2777),
    Rgba::hex(0x9333ea),
    Rgba::hex(0x4f46e5),
    Rgba::hex(0x0d9488),
    Rgba::hex(0x475569),
];
const FIRST: [&str; 16] = [
    "Aria", "Ben", "Clara", "David", "Elena", "Felix", "Grace", "Henry", "Iris", "Jack", "Maya",
    "Noah", "Priya", "Leo", "Sofia", "Omar",
];
const LAST: [&str; 16] = [
    "Patel", "Kim", "Rivera", "Chen", "Okafor", "Novak", "Silva", "Brooks", "Sato", "Meyer",
    "Hassan", "Lind", "Costa", "Walsh", "Park", "Diaz",
];
const TOPIC: [&str; 16] = [
    "Release Notes",
    "Build Pipeline",
    "Design Tokens",
    "Memory Profile",
    "Scroll Physics",
    "Layout Engine",
    "Shader Cache",
    "Window State",
    "Font Metrics",
    "Frame Pacing",
    "Asset Bundle",
    "Thread Pool",
    "Event Loop",
    "IPC Bridge",
    "Text Shaping",
    "Menu Actions",
];
const DETAIL: [&str; 16] = [
    "Updated draft",
    "Merged branch",
    "Reviewed diff",
    "Added benchmark",
    "Fixed regression",
    "Verified capture",
    "Triaged issue",
    "Closed milestone",
    "Pinned version",
    "Exported trace",
    "Tuned buffer",
    "Cleaned cache",
    "Synced schema",
    "Checked layout",
    "Logged sample",
    "Tagged build",
];
const CHANNEL: [&str; 16] = [
    "#desktop",
    "#rendering",
    "#perf",
    "#releases",
    "#design",
    "#infra",
    "#platform",
    "#core",
    "#qa",
    "#tooling",
    "#runtime",
    "#graphics",
    "#ui-kit",
    "#systems",
    "#triage",
    "#docs",
];

/// What a row shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub color: Rgba,
    pub title: Box<str>,
    pub subtitle: Box<str>,
    pub time: Box<str>,
}

fn hash(mut x: u32) -> u32 {
    x = (x ^ (x >> 16)).wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 13)).wrapping_mul(0xC2B2_AE35);
    x ^ (x >> 16)
}

fn row(index: u32) -> Row {
    let one = hash(SEED ^ index.wrapping_mul(GOLDEN));
    let two = hash(one.wrapping_add(GOLDEN));
    let word = |table: [&'static str; 16], bits: u32| table[(bits & 15) as usize];
    let [first, last] = [word(FIRST, one >> 4), word(LAST, one >> 8)];
    let [topic, detail] = [word(TOPIC, one >> 12), word(DETAIL, two)];
    let channel = word(CHANNEL, two >> 4);
    let [hour, minute, rev] = [(two >> 8) % 24, (two >> 16) % 60, (two >> 24) & 63];
    Row {
        color: PALETTE[(one % 12) as usize],
        title: format!("{first} {last} — {topic} #{index}").into(),
        subtitle: format!("{detail} in {channel} · rev {rev}").into(),
        time: format!("{hour:02}:{minute:02}").into(),
    }
}

pub(crate) fn rows(count: u32) -> Vec<Row> {
    (0..count).map(row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_row_is_the_one_the_runner_checks() {
        let first = row(0);
        assert_eq!(&*first.title, "Elena Meyer — Event Loop #0");
        assert_eq!(&*first.subtitle, "Tagged build in #desktop · rev 1");
        assert_eq!(&*first.time, "23:41");
    }
}
