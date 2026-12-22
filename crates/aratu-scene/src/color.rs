use bytemuck::{Pod, Zeroable};

/// An sRGB color with straight alpha, one byte per channel.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Pod, Zeroable)]
pub struct Rgba(pub [u8; 4]);

impl Rgba {
    pub const TRANSPARENT: Self = Self([0, 0, 0, 0]);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self([r, g, b, 255])
    }

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self([r, g, b, a])
    }

    pub const fn hex(rgb: u32) -> Self {
        Self([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255])
    }

    /// Returns the same color with another opacity, from 0 to 1.
    pub fn with_opacity(self, opacity: f32) -> Self {
        let [r, g, b, _] = self.0;
        Self([r, g, b, (opacity.clamp(0.0, 1.0) * 255.0).round() as u8])
    }

    /// Returns the color between this one and another, at `amount` of the way from 0 to 1.
    pub fn mix(self, other: Self, amount: f32) -> Self {
        let amount = amount.clamp(0.0, 1.0);
        Self(std::array::from_fn(|channel| {
            let [from, to] = [self.0[channel], other.0[channel]].map(f32::from);
            (from + (to - from) * amount).round() as u8
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mix_goes_from_one_color_to_the_other() {
        let (from, to) = (Rgba::new(0, 100, 200, 0), Rgba::new(200, 100, 0, 255));
        assert_eq!(from.mix(to, 0.0), from);
        assert_eq!(from.mix(to, 0.5), Rgba::new(100, 100, 100, 128));
        assert_eq!(from.mix(to, 2.0), to);
        assert_eq!(to.with_opacity(0.2), Rgba::new(200, 100, 0, 51));
    }
}
