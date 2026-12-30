//! How the claw moves, by the seconds since it was touched: a roll of quick snaps, and a hard one.

use std::f32::consts::PI;

pub(super) const LENGTH: f32 = 1.6;
pub(super) const BLADES: u32 = 24;

const BLADES_AT_REST: f32 = 20.0;
const BETWEEN_BLADES: f32 = 3.2 / 180.0 * PI;
const FADE: f32 = 0.11;
const FADE_OF_THE_LOGO: f32 = 0.05;

struct Snap {
    begins: f32,
    opening: f32,
    shutting: f32,
    width: f32,
    force: f32,
}

const HARD: Snap = Snap {
    begins: 0.47,
    opening: 0.24,
    shutting: 0.07,
    width: 78.0 / 180.0 * PI,
    force: 0.075,
};
const SNAPS: [Snap; 6] = [
    quick(0.0, 26.0),
    quick(0.1, 32.0),
    quick(0.19, 38.0),
    quick(0.28, 44.0),
    quick(0.37, 50.0),
    HARD,
];

const fn quick(begins: f32, degrees: f32) -> Snap {
    Snap {
        begins,
        opening: 0.04,
        shutting: 0.05,
        width: degrees / 180.0 * PI,
        force: 0.012,
    }
}

impl Snap {
    const fn end(&self) -> f32 {
        self.begins + self.opening + self.shutting
    }

    fn angle(&self, time: f32) -> f32 {
        let since = time - self.begins;
        if since < 0.0 || time > self.end() {
            0.0
        } else if since < self.opening {
            let left = 1.0 - since / self.opening;
            self.width * (1.0 - left.powi(3))
        } else {
            let part = (since - self.opening) / self.shutting;
            self.width * (1.0 - part.powi(2))
        }
    }

    fn passes_on_the_way_back(&self, angle: f32) -> Option<f32> {
        let left = 1.0 - angle / self.width;
        (left > 0.0).then(|| self.begins + self.opening + self.shutting * left.sqrt())
    }

    fn kick(&self, time: f32) -> f32 {
        let since = time - self.end();
        if since < 0.0 {
            0.0
        } else {
            self.force * (-11.0 * since).exp() * (34.0 * since).cos()
        }
    }
}

pub(super) fn finger(time: f32) -> f32 {
    SNAPS
        .iter()
        .map(|snap| snap.angle(time))
        .fold(0.0, f32::max)
}

pub(super) fn kick(time: f32) -> f32 {
    SNAPS.iter().map(|snap| snap.kick(time)).sum()
}

pub(super) fn blade_angle(number: u32) -> f32 {
    BETWEEN_BLADES * number as f32
}

// A blade lights up as the finger leaves it behind, and fades to what it is in the logo.
pub(super) fn blade_opacity(number: u32, time: f32) -> f32 {
    let angle = blade_angle(number);
    if finger(time) > angle {
        return 0.0;
    }
    let passes = SNAPS
        .iter()
        .filter_map(|snap| snap.passes_on_the_way_back(angle));
    let light = passes
        .filter(|pass| *pass <= time)
        .map(|pass| ((pass - time) / FADE).exp());
    let of_the_logo = if time < HARD.end() {
        1.0 - time / FADE_OF_THE_LOGO
    } else {
        1.0
    };
    light.fold(of_the_logo * opacity_at_rest(number), f32::max)
}

fn opacity_at_rest(number: u32) -> f32 {
    let part = number as f32 / BLADES_AT_REST;
    if part > 1.0 { 0.0 } else { 1.0 - 0.88 * part }
}
