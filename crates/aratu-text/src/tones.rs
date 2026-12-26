//! How heavy the edges of letters are by the color of a text, as Skia draws them on Android. Colors
//! fall in eight tones by how light they are, and each letter has a picture in each tone.

use aratu_scene::Rgba;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tone(pub u8);

impl Tone {
    const COUNT: usize = 8;

    pub(crate) fn of(color: Rgba) -> Self {
        let step = |channel| u32::from(Self::at(channel).light());
        let [red, green, blue, _] = color.0.map(step);
        Self::at(((54 * red + 183 * green + 19 * blue) >> 8) as u8)
    }

    fn at(light: u8) -> Self {
        Self(light >> 5)
    }

    fn light(self) -> u8 {
        self.0 << 5 | self.0 << 2 | self.0 >> 1
    }
}

pub(crate) struct Tones {
    gamma: f32,
    tables: [Option<Box<[u8; 256]>>; Tone::COUNT],
}

impl Tones {
    pub(crate) fn new(gamma: f32) -> Self {
        Self {
            gamma,
            tables: Default::default(),
        }
    }

    pub(crate) fn weigh<'a>(
        &mut self,
        tone: Tone,
        coverage: &[u8],
        weighed: &'a mut Vec<u8>,
    ) -> &'a [u8] {
        let table = self.table(tone);
        weighed.clear();
        weighed.extend(coverage.iter().map(|covered| table[usize::from(*covered)]));
        weighed
    }

    // The color is mixed with its opposite, for what is under a text is not known here.
    fn table(&mut self, tone: Tone) -> &[u8; 256] {
        let gamma = self.gamma;
        self.tables[usize::from(tone.0)].get_or_insert_with(|| {
            let own = f32::from(tone.light()) / 255.0;
            let under = 1.0 - own;
            let [linear, linear_under] = [own, under].map(|light| light.powf(gamma));
            Box::new(std::array::from_fn(|covered| {
                let share = covered as f32 / 255.0;
                let mixed = linear * share + linear_under * (1.0 - share);
                let seen = (mixed.powf(gamma.recip()) - under) / (own - under);
                (seen * 255.0).round() as u8
            }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Pixels of letters on Android 17: each in #000000, #202020 and so on up to #e0e0e0.
    const SEEN: [[u8; 8]; 15] = [
        [0, 0, 0, 0, 0, 0, 0, 0],
        [12, 13, 14, 15, 17, 19, 24, 35],
        [23, 26, 28, 31, 34, 38, 45, 57],
        [36, 39, 42, 46, 50, 56, 64, 77],
        [51, 56, 60, 65, 71, 78, 86, 99],
        [64, 70, 75, 81, 87, 94, 103, 115],
        [78, 85, 91, 98, 105, 112, 120, 131],
        [95, 104, 111, 118, 126, 133, 141, 150],
        [113, 123, 131, 138, 146, 152, 159, 167],
        [132, 143, 151, 159, 165, 171, 177, 184],
        [149, 161, 170, 177, 183, 188, 193, 199],
        [168, 181, 189, 195, 200, 205, 209, 213],
        [191, 204, 211, 216, 220, 223, 225, 228],
        [214, 226, 231, 234, 236, 238, 239, 240],
        [242, 249, 250, 251, 251, 252, 252, 252],
    ];

    #[test]
    fn a_pixel_is_as_heavy_in_each_tone_as_on_android() {
        let mut tones = Tones::new(1.4);
        let tables: [[u8; 256]; 8] = std::array::from_fn(|step| *tones.table(Tone(step as u8)));
        for seen in SEEN {
            let off = |covered: usize| {
                let pairs = tables.iter().zip(seen);
                pairs.map(move |(table, seen)| table[covered].abs_diff(seen))
            };
            let least = (0..256).filter_map(|covered| off(covered).max()).min();
            assert!(least <= Some(1), "{seen:?}");
        }
        assert!(
            tables
                .iter()
                .all(|table| (table[0], table[255]) == (0, 255))
        );
    }

    #[test]
    fn a_color_has_the_tone_of_the_gray_it_shares_letters_with_on_android() {
        let tones = [
            (0x00_00_ff, 0),
            (0xff_00_00, 1),
            (0x62_5b_71, 2),
            (0x25_63_eb, 3),
            (0x16_a3_4a, 4),
            (0x00_ff_00, 5),
            (0xff_ff_ff, 7),
        ];
        for (color, tone) in tones {
            assert_eq!(Tone::of(Rgba::hex(color)), Tone(tone), "{color:06x}");
        }
        let grays = (0..=255).map(|light| Tone::of(Rgba::rgb(light, light, light)).0);
        assert!(grays.eq((0..=255).map(|light| light >> 5)));
    }
}
