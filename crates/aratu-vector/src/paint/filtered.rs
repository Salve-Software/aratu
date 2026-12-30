//! Runs the steps of a filter. Most of them work on a shadow: one color, and how much it covers of
//! each pixel, which is a byte for each and not four.

use std::borrow::Cow;
use std::rc::Rc;
use std::sync::LazyLock;

use super::blur::{blur, grow};
use super::canvas::share;
use crate::filter::{Blend, Combine, Filter, Share, Source, Step};
use crate::{Affine, Color};

type Texel = [u8; 4];
type Tables = [[u8; 256]; 4];

const BLACK: [u8; 3] = [0; 3];

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Pixels {
    Nothing,
    Shade([u8; 3], Vec<u8>),
    Colors(Vec<u8>),
}

struct Run<'a> {
    map: &'a Affine,
    width: usize,
    count: usize,
    picture: Rc<Pixels>,
    shape: Rc<Pixels>,
    made: Vec<Rc<Pixels>>,
    last_steps_that_take_it: Vec<usize>,
}

impl Filter {
    pub(super) fn run(&self, map: &Affine, picture: Vec<u8>, width: usize) -> Rc<Pixels> {
        let (texels, _) = picture.as_chunks::<4>();
        let count = texels.len();
        let covers = texels.iter().map(|texel| texel[3]).collect();
        let shape = Rc::new(Pixels::Shade(BLACK, covers));
        let in_light = self.mixes_light && self.mixes_colors_of_picture();
        let picture = Pixels::Colors(picture);
        let picture = if in_light {
            picture.by_tables(&TO_LIGHT)
        } else {
            picture
        };
        let mut run = Run {
            map,
            width,
            count,
            picture: Rc::new(picture),
            shape,
            made: Vec::with_capacity(self.steps.len()),
            last_steps_that_take_it: self.last_steps_that_take_each(),
        };
        for (at, step) in self.steps.iter().enumerate() {
            let made = run.make(step, in_light);
            run.made.push(Rc::new(made));
            run.forget_after(at);
        }
        let shown = run.pixels_of(self.shown);
        if in_light {
            Rc::new(shown.by_tables(&FROM_LIGHT))
        } else {
            shown
        }
    }

    fn last_steps_that_take_each(&self) -> Vec<usize> {
        let mut until = vec![0; self.steps.len()];
        let mut note = |source: Source, at: usize| {
            if let Source::Step(made) = source {
                until[usize::from(made)] = at;
            }
        };
        for (at, step) in self.steps.iter().enumerate() {
            for source in step.sources() {
                note(source, at);
            }
        }
        note(self.shown, usize::MAX);
        until
    }
}

impl Run<'_> {
    fn pixels_of(&self, source: Source) -> Rc<Pixels> {
        match source {
            Source::Picture => Rc::clone(&self.picture),
            Source::Shape => Rc::clone(&self.shape),
            Source::Step(at) => Rc::clone(&self.made[usize::from(at)]),
            Source::Nothing => Rc::new(Pixels::Nothing),
        }
    }

    fn forget_after(&mut self, at: usize) {
        for (made, until) in self.made.iter_mut().zip(&self.last_steps_that_take_it) {
            if *until <= at && !matches!(**made, Pixels::Nothing) {
                *made = Rc::new(Pixels::Nothing);
            }
        }
    }

    fn make(&self, step: &Step, in_light: bool) -> Pixels {
        let [across, down] = self.map.stretch();
        let [one, other] = step.sources().map(|source| self.pixels_of(source));
        match step {
            Step::Flood(color) => self.flood(*color, in_light),
            Step::Matrix(_, rows) => one.by_matrix(rows, self.count),
            Step::Tables(_, tables) => one.by_tables(tables),
            Step::Move(_, by) => {
                let by = self.map.apply_to_way(*by).map(|side| side.round() as i32);
                one.each(|values, channels| moved(values, [self.width, channels], by))
            }
            Step::Blur(_, [x, y]) => {
                let deviations = [x * across, y * down];
                one.each(|values, channels| blur(values, [self.width, channels], deviations))
            }
            Step::Grow(_, [x, y]) => {
                let by = [x * across, y * down].map(|side| side.round() as i32);
                one.each(|values, channels| grow(values, [self.width, channels], by))
            }
            Step::Combine(how, _) => one.combined(&other, *how),
            Step::Blend(how, _) => one.blended(&other, *how),
        }
    }

    fn flood(&self, [red, green, blue, alpha]: Color, in_light: bool) -> Pixels {
        if alpha <= 0.0 {
            return Pixels::Nothing;
        }
        let mut color = [red, green, blue].map(|channel| byte(channel / alpha));
        if in_light {
            color = color.map(|channel| TO_LIGHT[0][usize::from(channel)]);
        }
        Pixels::Shade(color, vec![byte(alpha); self.count])
    }
}

impl Pixels {
    fn each(&self, make: impl FnOnce(&[u8], usize) -> Vec<u8>) -> Self {
        let (values, channels) = match self {
            Self::Nothing => return Self::Nothing,
            Self::Shade(_, covers) => (covers, 1),
            Self::Colors(texels) => (texels, 4),
        };
        let made = make(values, channels);
        match self {
            Self::Shade(color, _) => Self::Shade(*color, made),
            _ => Self::Colors(made),
        }
    }

    #[inline(never)]
    fn texels(&self, count: usize) -> Cow<'_, [u8]> {
        match self {
            Self::Nothing => Cow::Owned(vec![0; count * 4]),
            Self::Shade([red, green, blue], covers) => {
                let solid = [*red, *green, *blue, 255];
                let texel = |cover: &u8| solid.map(|channel| share(channel, *cover));
                Cow::Owned(covers.iter().flat_map(texel).collect())
            }
            Self::Colors(texels) => Cow::Borrowed(texels),
        }
    }

    fn covers(&self, count: usize) -> Cow<'_, [u8]> {
        match self {
            Self::Nothing => Cow::Owned(vec![0; count]),
            Self::Shade(_, covers) => Cow::Borrowed(covers),
            Self::Colors(texels) => Cow::Owned(texels.iter().skip(3).step_by(4).copied().collect()),
        }
    }

    fn count(&self) -> usize {
        match self {
            Self::Nothing => 0,
            Self::Shade(_, covers) => covers.len(),
            Self::Colors(texels) => texels.len() / 4,
        }
    }

    fn by_matrix(&self, rows: &[[f32; 5]; 4], count: usize) -> Self {
        let of_nothing = multiplied(rows, [0.0; 4]);
        let has_one_color = rows[..3].iter().all(|row| row[3] == 0.0);
        let color = match self {
            Self::Nothing if of_nothing[3] == 0 => return Self::Nothing,
            Self::Nothing => BLACK,
            Self::Shade(color, _) if has_one_color => *color,
            _ => {
                let texels = self.texels(count);
                let texel = |texel: &Texel| premultiplied(multiplied(rows, plain(*texel)));
                return Self::Colors(texels.as_chunks().0.iter().flat_map(texel).collect());
            }
        };
        let [red, green, blue] = color.map(|channel| f32::from(channel) / 255.0);
        let mut table = std::array::from_fn(|cover| {
            multiplied(rows, [red, green, blue, cover as f32 / 255.0])[3]
        });
        table[0] = of_nothing[3];
        let [red, green, blue, _] = multiplied(rows, [red, green, blue, 1.0]);
        let covers = self.covers(count);
        Self::Shade([red, green, blue], by_table(&covers, &table))
    }

    fn by_tables(&self, tables: &Tables) -> Self {
        match self {
            Self::Nothing => Self::Nothing,
            Self::Shade(color, covers) => {
                let color = [0, 1, 2].map(|at| tables[at][usize::from(color[at])]);
                Self::Shade(color, by_table(covers, &tables[3]))
            }
            Self::Colors(texels) => {
                let texel = |texel: &Texel| {
                    let plain = plain(*texel).map(byte);
                    premultiplied([0, 1, 2, 3].map(|at| tables[at][usize::from(plain[at])]))
                };
                Self::Colors(texels.as_chunks().0.iter().flat_map(texel).collect())
            }
        }
    }

    fn combined(&self, other: &Self, how: Combine) -> Self {
        let count = self.count().max(other.count());
        match (self, other, how) {
            (Self::Nothing, one, Combine::Shares([_, share]))
            | (one, Self::Nothing, Combine::Shares([share, _])) => match share {
                Share::All | Share::Uncovered => one.clone(),
                Share::None | Share::Covered => Self::Nothing,
            },
            (Self::Shade(color, covers), other, Combine::Shares([_, Share::None])) => {
                Self::Shade(*color, how.of::<1>(covers, &other.covers(count)))
            }
            (Self::Shade(color, one), Self::Shade(under, other), _)
                if color == under && how.keeps_color(*color) =>
            {
                Self::Shade(*color, how.of::<1>(one, other))
            }
            _ => Self::Colors(how.of::<4>(&self.texels(count), &other.texels(count))),
        }
    }

    fn blended(&self, under: &Self, how: Blend) -> Self {
        let count = self.count().max(under.count());
        match (self, under) {
            (Self::Nothing, other) | (other, Self::Nothing) => return other.clone(),
            _ => {}
        }
        let (above, under) = (self.texels(count), under.texels(count));
        let pairs = above.as_chunks().0.iter().zip(under.as_chunks().0);
        Self::Colors(
            pairs
                .flat_map(|(above, under)| how.of(*above, *under))
                .collect(),
        )
    }
}

#[inline(never)]
fn multiplied(rows: &[[f32; 5]; 4], [red, green, blue, alpha]: [f32; 4]) -> Texel {
    let by = [red, green, blue, alpha, 1.0];
    rows.map(|row| byte(row.iter().zip(by).map(|(row, by)| row * by).sum()))
}

fn by_table(covers: &[u8], table: &[u8; 256]) -> Vec<u8> {
    covers
        .iter()
        .map(|cover| table[usize::from(*cover)])
        .collect()
}

impl Combine {
    // Whether two pictures in one color make a third one in it.
    fn keeps_color(self, color: [u8; 3]) -> bool {
        match self {
            Self::Arithmetic([both, .., always]) => {
                always == 0.0 && (both == 0.0 || color == BLACK)
            }
            Self::Shares(_) => true,
        }
    }

    // The last channel of a pixel is how much of it is covered.
    fn of<const N: usize>(self, one: &[u8], other: &[u8]) -> Vec<u8> {
        let pairs = one.as_chunks::<N>().0.iter().zip(other.as_chunks::<N>().0);
        let [one_left, other_left] = match self {
            Self::Shares(shares) => shares.map(Share::of_what_covers),
            Self::Arithmetic(by) => {
                return pairs
                    .flat_map(|(one, other)| reckoned(one, other, by))
                    .collect();
            }
        };
        let laid = pairs.flat_map(|(one, other)| {
            let by = (other[N - 1] & one_left[0]) ^ one_left[1];
            let under = (one[N - 1] & other_left[0]) ^ other_left[1];
            let part = |at: usize| share(one[at], by).saturating_add(share(other[at], under));
            std::array::from_fn::<u8, N, _>(part)
        });
        laid.collect()
    }
}

impl Share {
    // With these bits of what the other one covers, and these turned around then.
    fn of_what_covers(self) -> [u8; 2] {
        match self {
            Self::None => [0, 0],
            Self::All => [0, 255],
            Self::Covered => [255, 0],
            Self::Uncovered => [255, 255],
        }
    }
}

fn reckoned<const N: usize>(
    one: &[u8; N],
    other: &[u8; N],
    [both, first, second, always]: [f32; 4],
) -> [u8; N] {
    let made: [u8; N] = std::array::from_fn(|at| {
        let [one, other] = [one[at], other[at]].map(|value| f32::from(value) / 255.0);
        byte(both * one * other + first * one + second * other + always)
    });
    made.map(|channel| channel.min(made[N - 1]))
}

impl Blend {
    fn of(self, above: Texel, under: Texel) -> Texel {
        let [alpha, below] = [above[3], under[3]].map(|alpha| f32::from(alpha) / 255.0);
        let all = alpha + below - alpha * below;
        let (colors, under_colors) = (plain(above), plain(under));
        let mixed = |at: usize| {
            let (one, other) = (colors[at], under_colors[at]);
            let mixed = self.mix(one, other);
            byte(
                alpha * (1.0 - below) * one + below * (1.0 - alpha) * other + alpha * below * mixed,
            )
        };
        [mixed(0), mixed(1), mixed(2), byte(all)]
    }

    #[inline(never)]
    fn mix(self, above: f32, under: f32) -> f32 {
        let screen = |one: f32, other: f32| one + other - one * other;
        let hard_light = |above: f32, under: f32| {
            if above <= 0.5 {
                under * 2.0 * above
            } else {
                screen(under, 2.0 * above - 1.0)
            }
        };
        match self {
            Self::Multiply => above * under,
            Self::Screen => screen(above, under),
            Self::Darken => above.min(under),
            Self::Lighten => above.max(under),
            Self::Overlay => hard_light(under, above),
            Self::HardLight => hard_light(above, under),
            Self::SoftLight if above <= 0.5 => under - (1.0 - 2.0 * above) * under * (1.0 - under),
            Self::SoftLight => {
                let lit = if under <= 0.25 {
                    ((16.0 * under - 12.0) * under + 4.0) * under
                } else {
                    under.sqrt()
                };
                under + (2.0 * above - 1.0) * (lit - under)
            }
            Self::Dodge if under <= 0.0 => 0.0,
            Self::Dodge if above >= 1.0 => 1.0,
            Self::Dodge => (under / (1.0 - above)).min(1.0),
            Self::Burn if under >= 1.0 => 1.0,
            Self::Burn if above <= 0.0 => 0.0,
            Self::Burn => 1.0 - ((1.0 - under) / above).min(1.0),
            Self::Difference => (above - under).abs(),
            Self::Exclusion => above + under - 2.0 * above * under,
        }
    }
}

static TO_LIGHT: LazyLock<Tables> = LazyLock::new(|| {
    gamma(|value| {
        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    })
});

static FROM_LIGHT: LazyLock<Tables> = LazyLock::new(|| {
    gamma(|value| {
        if value <= 0.003_130_8 {
            value * 12.92
        } else {
            1.055 * value.powf(1.0 / 2.4) - 0.055
        }
    })
});

fn gamma(of: impl Fn(f32) -> f32) -> Tables {
    let color = std::array::from_fn(|value| byte(of(value as f32 / 255.0)));
    [
        color,
        color,
        color,
        std::array::from_fn(|value| value as u8),
    ]
}

fn byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn premultiplied([red, green, blue, alpha]: Texel) -> Texel {
    let [red, green, blue] = [red, green, blue].map(|channel| share(channel, alpha));
    [red, green, blue, alpha]
}

// The color without what it covers.
fn plain(texel: Texel) -> [f32; 4] {
    let [.., alpha] = texel;
    if alpha == 0 {
        return [0.0; 4];
    }
    let by = 1.0 / f32::from(alpha);
    let [red, green, blue, _] = texel.map(|channel| (f32::from(channel) * by).min(1.0));
    [red, green, blue, f32::from(alpha) / 255.0]
}

fn moved(values: &[u8], [width, channels]: [usize; 2], [right, down]: [i32; 2]) -> Vec<u8> {
    let mut moved = vec![0; values.len()];
    let across = width * channels;
    let aside = right.unsigned_abs() as usize * channels;
    let (up, rows) = (down.unsigned_abs() as usize, values.len() / across);
    if aside >= across || up >= rows {
        return moved;
    }
    let (from, to) = if right < 0 { (aside, 0) } else { (0, aside) };
    let (first, last) = if down < 0 { (up, 0) } else { (0, up) };
    for row in 0..rows - up {
        let source = &values[(row + first) * across + from..][..across - aside];
        moved[(row + last) * across + to..][..across - aside].copy_from_slice(source);
    }
    moved
}
