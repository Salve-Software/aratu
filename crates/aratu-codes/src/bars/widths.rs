// Ink that spreads makes bars wider and gaps narrower, so what counts most is each bar with the gap beside it.
fn difference<const N: usize>(widths: &[f32], pattern: [u8; N]) -> f32 {
    let modules: f32 = pattern.iter().map(|width| f32::from(*width)).sum();
    let scale = modules / widths.iter().sum::<f32>();
    let apart = |at: usize| widths[at] * scale - f32::from(pattern[at]);
    let alone: f32 = (0..N).map(|at| apart(at).abs()).sum();
    let pairs: f32 = (1..N).map(|at| (apart(at - 1) + apart(at)).abs()).sum();
    pairs + alone / 2.0
}

pub(super) fn is_like<const N: usize>(widths: &[f32], pattern: [u8; N], limit: f32) -> bool {
    difference(widths, pattern) < limit
}

pub(super) fn nearest<const N: usize>(
    widths: &[f32],
    patterns: impl Iterator<Item = [u8; N]>,
    limit: f32,
) -> Option<usize> {
    let differences = patterns
        .map(|pattern| difference(widths, pattern))
        .enumerate();
    let nearest = differences.min_by(|one, other| one.1.total_cmp(&other.1));
    nearest
        .filter(|(_, difference)| *difference < limit)
        .map(|(at, _)| at)
}

pub(super) fn is_one_module(width: f32, module: f32) -> bool {
    (0.4..1.8).contains(&(width / module))
}
