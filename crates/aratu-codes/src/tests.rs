mod timings;

use super::*;

pub(crate) struct Chance(u64);

impl Chance {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub(crate) fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % end
    }

    pub(crate) fn between(&mut self, least: f32, most: f32) -> f32 {
        least + (most - least) * self.below(10_000) as f32 / 10_000.0
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Look {
    pub pixels_in_module: f32,
    pub turn: f32,
    pub lean: [f32; 2],
    pub blur: f32,
    pub noise: f32,
    pub shadow: f32,
    pub ink: f32,
}

pub(crate) const STRAIGHT: Look = Look {
    pixels_in_module: 4.0,
    turn: 0.0,
    lean: [0.0; 2],
    blur: 0.0,
    noise: 0.0,
    shadow: 0.0,
    ink: 20.0,
};

pub(crate) struct Picture {
    pixels: Vec<u8>,
    size: [usize; 2],
}

impl Picture {
    pub(crate) fn take(
        size: [usize; 2],
        look: Look,
        chance: &mut Chance,
        is_dark: impl Fn([f32; 2]) -> bool,
    ) -> Self {
        let (sine, cosine) = look.turn.to_radians().sin_cos();
        let mut pixels = Vec::with_capacity(size[0] * size[1]);
        for at in 0..size[0] * size[1] {
            let pixel = [at % size[0], at / size[0]];
            let mut light = 0.0;
            for part in 0..9 {
                let spread = [part % 3, part / 3].map(|it| (it as f32 - 1.0) / 3.0);
                let spread = spread.map(|it| it * (1.0 + look.blur * look.pixels_in_module));
                let [x, y] = [0, 1].map(|side| {
                    let middle = size[side] as f32 / 2.0;
                    (pixel[side] as f32 + 0.5 + spread[side] - middle) / look.pixels_in_module
                });
                let deep = 1.0 + (x * look.lean[0] + y * look.lean[1]) / 1_000.0;
                let place = [x * cosine + y * sine, y * cosine - x * sine];
                let is_dark = is_dark(place.map(|side| side / deep));
                light += if is_dark { look.ink } else { 230.0 };
            }
            let shade = 1.0 - look.shadow * pixel[0] as f32 / size[0] as f32;
            let noise = chance.between(-look.noise, look.noise);
            pixels.push((light / 9.0 * shade + noise).clamp(0.0, 255.0) as u8);
        }
        Self { pixels, size }
    }

    pub(crate) fn luma(&self) -> Luma<'_> {
        Luma::new(&self.pixels, self.size, self.size[0]).expect("a whole image")
    }
}

pub(crate) fn dark_modules(
    size: usize,
    is_dark: impl Fn([usize; 2]) -> bool,
) -> impl Fn([f32; 2]) -> bool {
    move |place| {
        let place = place.map(|side| side + size as f32 / 2.0);
        let is_inside = place.iter().all(|side| (0.0..size as f32).contains(side));
        is_inside && is_dark(place.map(|side| side as usize))
    }
}

struct Sample {
    kind: CodeKind,
    text: &'static str,
    size: [usize; 2],
}

const LINK: Sample = Sample {
    kind: CodeKind::Qr,
    text: "https://tide.example/harbors/7",
    size: [320, 240],
};
const PAYMENT: Sample = Sample {
    kind: CodeKind::Qr,
    text: "00020126580014br.gov.bcb.pix0136123e4567-e12b-12d3-a456-426655440000\
           5204000053039865802BR5913Fulano de Tal6008BRASILIA62070503***63041D3D",
    size: [480, 400],
};
const SAMPLES: [Sample; 2] = [LINK, PAYMENT];
const ALL: [CodeKind; 1] = [CodeKind::Qr];

impl Sample {
    fn picture(&self, look: Look, chance: &mut Chance) -> Picture {
        let grid = QrGrid::new(self.text).expect("a code");
        let is_dark = dark_modules(grid.size(), |module| grid.is_dark(module));
        Picture::take(self.size, look, chance, is_dark)
    }

    fn is_read(&self, look: Look, chance: &mut Chance) -> bool {
        let codes = read_luma(self.picture(look, chance).luma(), &ALL);
        let is_right = |code: &Code| code.kind == self.kind && code.text == self.text;
        assert!(
            codes.len() < 2 && codes.iter().all(is_right),
            "{look:?}: {codes:?}"
        );
        !codes.is_empty()
    }
}

#[test]
fn a_code_is_read_however_it_is_turned() {
    let mut chance = Chance::new(1);
    for sample in SAMPLES {
        for turn in (0..360).step_by(13) {
            let look = Look {
                turn: turn as f32,
                ..STRAIGHT
            };
            assert!(
                sample.is_read(look, &mut chance),
                "{:?} by {turn} degrees",
                sample.kind
            );
        }
    }
}

#[test]
fn nothing_is_read_where_there_is_no_code() {
    let mut chance = Chance::new(3);
    for _ in 0..24 {
        let look = Look {
            turn: chance.between(0.0, 360.0),
            noise: 6.0,
            ..STRAIGHT
        };
        let dots: Vec<bool> = (0..90 * 90).map(|_| chance.below(2) == 0).collect();
        let is_dark = dark_modules(90, |[x, y]| dots[y * 90 + x]);
        let picture = Picture::take([480, 480], look, &mut chance, is_dark);
        assert_eq!(read_luma(picture.luma(), &ALL), []);
    }
}
