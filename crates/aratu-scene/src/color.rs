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

    /// Returns the color that is seen when this one is painted over another.
    pub fn over(self, below: Self) -> Self {
        let [own, under] = [self, below].map(|color| f32::from(color.0[3]) / 255.0);
        let alpha = own + under * (1.0 - own);
        if alpha <= 0.0 {
            return Self::TRANSPARENT;
        }
        let channel = |at: usize| {
            let [own_channel, channel_under] = [self, below].map(|color| f32::from(color.0[at]));
            let seen = own_channel * own + channel_under * under * (1.0 - own);
            (seen / alpha).round() as u8
        };
        Self([
            channel(0),
            channel(1),
            channel(2),
            (alpha * 255.0).round() as u8,
        ])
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

    #[test]
    fn a_color_hides_as_much_of_the_one_below_as_its_opacity() {
        let (red, white) = (Rgba::rgb(255, 0, 0), Rgba::WHITE);
        assert_eq!(red.over(white), red);
        assert_eq!(Rgba::TRANSPARENT.over(red), red);
        assert_eq!(red.with_opacity(0.6).over(white), Rgba::rgb(255, 102, 102));
        let both = red.with_opacity(0.6).over(red.with_opacity(0.6));
        assert_eq!(both, Rgba::new(255, 0, 0, 214));
    }
}
