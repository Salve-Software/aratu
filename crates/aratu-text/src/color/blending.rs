//! How a color goes over another, as OpenType and CSS name the ways.

use read_fonts::model::glyph::color::CompositeMode;

use super::Rgba;

type Hue = [f32; 3];

/// Composites premultiplied `source` onto premultiplied `below` as the W3C compositing modes do.
pub(super) fn composite(mode: CompositeMode, source: Rgba, below: Rgba) -> Rgba {
    let (sa, ba) = (source[3], below[3]);
    let weigh = |ours: f32, theirs: f32| {
        std::array::from_fn(|channel| source[channel] * ours + below[channel] * theirs)
    };
    let blended = |mix: fn(f32, f32) -> f32| {
        let (over, under) = (1.0 - ba, 1.0 - sa);
        std::array::from_fn(|channel| match channel {
            3 => sa + ba * under,
            _ => {
                let color = |of: &Rgba, alpha: f32| match alpha > 0.0 {
                    true => of[channel] / alpha,
                    false => 0.0,
                };
                source[channel] * over
                    + below[channel] * under
                    + sa * ba * mix(color(&below, ba), color(&source, sa))
            }
        })
    };
    match mode {
        CompositeMode::Clear => [0.0; 4],
        CompositeMode::Src => source,
        CompositeMode::Dest => below,
        CompositeMode::DestOver => weigh(1.0 - ba, 1.0),
        CompositeMode::SrcIn => weigh(ba, 0.0),
        CompositeMode::DestIn => weigh(0.0, sa),
        CompositeMode::SrcOut => weigh(1.0 - ba, 0.0),
        CompositeMode::DestOut => weigh(0.0, 1.0 - sa),
        CompositeMode::SrcAtop => weigh(ba, 1.0 - sa),
        CompositeMode::DestAtop => weigh(1.0 - ba, sa),
        CompositeMode::Xor => weigh(1.0 - ba, 1.0 - sa),
        CompositeMode::Plus => weigh(1.0, 1.0).map(|channel: f32| channel.min(1.0)),
        CompositeMode::Screen => blended(|below, source| below + source - below * source),
        CompositeMode::Overlay => blended(|below, source| hard_light(source, below)),
        CompositeMode::Darken => blended(f32::min),
        CompositeMode::Lighten => blended(f32::max),
        CompositeMode::ColorDodge => blended(|below, source| match (below, source) {
            (0.0, _) => 0.0,
            (_, source) if source >= 1.0 => 1.0,
            (below, source) => (below / (1.0 - source)).min(1.0),
        }),
        CompositeMode::ColorBurn => blended(|below, source| match (below, source) {
            (below, _) if below >= 1.0 => 1.0,
            (_, 0.0) => 0.0,
            (below, source) => 1.0 - ((1.0 - below) / source).min(1.0),
        }),
        CompositeMode::HardLight => blended(hard_light),
        CompositeMode::SoftLight => blended(soft_light),
        CompositeMode::Difference => blended(|below, source| (below - source).abs()),
        CompositeMode::Exclusion => blended(|below, source| below + source - 2.0 * below * source),
        CompositeMode::Multiply => blended(|below, source| below * source),
        CompositeMode::HslHue => hsl(source, below, |s, b| {
            lit(saturated(s, saturation(b)), luminosity(b))
        }),
        CompositeMode::HslSaturation => hsl(source, below, |s, b| {
            lit(saturated(b, saturation(s)), luminosity(b))
        }),
        CompositeMode::HslColor => hsl(source, below, |s, b| lit(s, luminosity(b))),
        CompositeMode::HslLuminosity => hsl(source, below, |s, b| lit(b, luminosity(s))),
        _ => weigh(1.0, 1.0 - sa),
    }
}

fn hard_light(below: f32, source: f32) -> f32 {
    match source <= 0.5 {
        true => below * 2.0 * source,
        false => below + (2.0 * source - 1.0) - below * (2.0 * source - 1.0),
    }
}

fn soft_light(below: f32, source: f32) -> f32 {
    if source <= 0.5 {
        return below - (1.0 - 2.0 * source) * below * (1.0 - below);
    }
    let lifted = match below <= 0.25 {
        true => ((16.0 * below - 12.0) * below + 4.0) * below,
        false => below.sqrt(),
    };
    below + (2.0 * source - 1.0) * (lifted - below)
}

/// Blends the two colors with a non-separable mode and composites the result over `below`.
fn hsl(source: Rgba, below: Rgba, mix: fn(Hue, Hue) -> Hue) -> Rgba {
    let (sa, ba) = (source[3], below[3]);
    let color = |of: Rgba, alpha: f32| -> Hue {
        std::array::from_fn(|channel| match alpha > 0.0 {
            true => of[channel] / alpha,
            false => 0.0,
        })
    };
    let mixed = mix(color(source, sa), color(below, ba));
    std::array::from_fn(|channel| match channel {
        3 => sa + ba * (1.0 - sa),
        _ => source[channel] * (1.0 - ba) + below[channel] * (1.0 - sa) + sa * ba * mixed[channel],
    })
}

fn luminosity([red, green, blue]: Hue) -> f32 {
    0.3 * red + 0.59 * green + 0.11 * blue
}

fn saturation(color: Hue) -> f32 {
    let (low, high) = color
        .iter()
        .fold((f32::MAX, f32::MIN), |(low, high), channel| {
            (low.min(*channel), high.max(*channel))
        });
    high - low
}

/// `color` with its luminosity set, brought back into range.
fn lit(color: Hue, luminosity_wanted: f32) -> Hue {
    let shift = luminosity_wanted - luminosity(color);
    let moved = color.map(|channel| channel + shift);
    let light = luminosity(moved);
    let (low, high) = moved
        .iter()
        .fold((f32::MAX, f32::MIN), |(low, high), channel| {
            (low.min(*channel), high.max(*channel))
        });
    moved.map(|channel| {
        let mut channel = channel;
        if low < 0.0 {
            channel = light + (channel - light) * light / (light - low);
        }
        if high > 1.0 {
            channel = light + (channel - light) * (1.0 - light) / (high - light);
        }
        channel
    })
}

/// `color` with its saturation set, keeping the order of its channels.
fn saturated(color: Hue, wanted: f32) -> Hue {
    let low = color.iter().copied().fold(f32::MAX, f32::min);
    let spread = saturation(color);
    match spread > 0.0 {
        true => color.map(|channel| (channel - low) * wanted / spread),
        false => [0.0; 3],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porter_duff_modes_weigh_by_alpha() {
        let (source, below) = ([0.5, 0.0, 0.0, 0.5], [0.0, 0.25, 0.0, 0.25]);
        assert_eq!(
            composite(CompositeMode::SrcOver, source, below),
            [0.5, 0.125, 0.0, 0.625]
        );
        assert_eq!(
            composite(CompositeMode::DestOver, source, below),
            [0.375, 0.25, 0.0, 0.625]
        );
        assert_eq!(
            composite(CompositeMode::SrcIn, source, below),
            [0.125, 0.0, 0.0, 0.125]
        );
        assert_eq!(
            composite(CompositeMode::DestOut, source, below),
            [0.0, 0.125, 0.0, 0.125]
        );
        assert_eq!(
            composite(CompositeMode::Xor, source, below),
            [0.375, 0.125, 0.0, 0.5]
        );
        assert_eq!(composite(CompositeMode::Clear, source, below), [0.0; 4]);
    }

    #[test]
    fn blend_modes_mix_opaque_colors_as_specified() {
        let (source, below) = ([0.5, 0.2, 1.0, 1.0], [0.4, 0.8, 0.5, 1.0]);
        let close = |mode, wanted: [f32; 3]| {
            let found = composite(mode, source, below);
            assert_eq!(found[3], 1.0);
            for channel in 0..3 {
                assert!(
                    (found[channel] - wanted[channel]).abs() < 1e-5,
                    "{mode:?}: {found:?} for {wanted:?}"
                );
            }
        };
        close(CompositeMode::Multiply, [0.2, 0.16, 0.5]);
        close(CompositeMode::Screen, [0.7, 0.84, 1.0]);
        close(CompositeMode::Darken, [0.4, 0.2, 0.5]);
        close(CompositeMode::Overlay, [0.4, 0.68, 1.0]);
        close(CompositeMode::Difference, [0.1, 0.6, 0.5]);
        close(CompositeMode::HslLuminosity, {
            let lift = luminosity([0.5, 0.2, 1.0]) - luminosity([0.4, 0.8, 0.5]);
            [0.4 + lift, 0.8 + lift, 0.5 + lift]
        });
    }
}
