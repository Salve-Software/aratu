#[cfg(target_os = "android")]
use super::fling::Fling;

/// How fast a page is reached, in radians a second: critically damped, there in about 0.35 s.
const PAGE_PULL: f32 = 25.0;
/// How near a page, in points, and how slow, in points a second, is there.
const THERE: f32 = 0.25;
const STILL: f32 = 5.0;

/// The way to a place, critically damped: how far from it, how fast at the start, and since when.
#[derive(Clone, Copy)]
struct Toward {
    from: f32,
    speed: f32,
    elapsed: f32,
}

impl Toward {
    /// How far from the place it is, and how fast it goes, after `elapsed` seconds.
    fn at(self, elapsed: f32) -> (f32, f32) {
        let rate = self.speed + PAGE_PULL * self.from;
        let fade = (-PAGE_PULL * elapsed).exp();
        let away = (self.from + rate * elapsed) * fade;
        (
            away,
            (rate - PAGE_PULL * (self.from + rate * elapsed)) * fade,
        )
    }
}

#[derive(Clone, Default)]
pub(super) struct Momentum {
    #[cfg(target_os = "android")]
    fling: Option<Fling>,
    #[cfg(not(target_os = "android"))]
    speed: f32,
    toward: Option<Toward>,
}

pub(super) struct Step {
    pub(super) distance: f32,
    pub(super) velocity: f32,
    pub(super) moving: bool,
}

impl Momentum {
    /// Goes `by` points to a place, no faster than gets there without passing it.
    pub(super) fn toward(&mut self, by: f32, velocity: f32) -> bool {
        self.stop();
        let most = PAGE_PULL * by.abs();
        let speed = match velocity * by > 0.0 {
            true => velocity.clamp(-most, most),
            false => velocity,
        };
        self.toward = (by.abs() >= THERE).then_some(Toward {
            from: -by,
            speed,
            elapsed: 0.0,
        });
        self.toward.is_some()
    }

    pub(super) fn start(&mut self, velocity: f32) -> bool {
        #[cfg(target_os = "android")]
        {
            self.fling = Fling::new(velocity);
            self.fling.is_some()
        }
        #[cfg(not(target_os = "android"))]
        {
            self.speed = velocity;
            self.speed != 0.0
        }
    }

    pub(super) fn is_moving(&self) -> bool {
        if self.toward.is_some() {
            return true;
        }
        #[cfg(target_os = "android")]
        {
            self.fling.is_some()
        }
        #[cfg(not(target_os = "android"))]
        {
            self.speed != 0.0
        }
    }

    pub(super) fn stop(&mut self) -> bool {
        let toward = self.toward.take().is_some();
        #[cfg(target_os = "android")]
        {
            self.fling.take().is_some() || toward
        }
        #[cfg(not(target_os = "android"))]
        {
            std::mem::take(&mut self.speed) != 0.0 || toward
        }
    }

    pub(super) fn advance(&mut self, dt: f32) -> Option<Step> {
        if let Some(toward) = &mut self.toward {
            let (before, _) = toward.at(toward.elapsed);
            toward.elapsed += dt;
            let (away, velocity) = toward.at(toward.elapsed);
            let there = away.abs() < THERE && velocity.abs() < STILL;
            if there {
                self.toward = None;
            }
            return Some(Step {
                distance: if there { -before } else { away - before },
                velocity: if there { 0.0 } else { velocity },
                moving: !there,
            });
        }
        #[cfg(target_os = "android")]
        {
            let (distance, velocity, moving) = self.fling.as_mut()?.advance(dt);
            if !moving {
                self.fling = None;
            }
            Some(Step {
                distance,
                velocity,
                moving,
            })
        }
        #[cfg(not(target_os = "android"))]
        {
            const DECAY: f32 = 2.002;
            const SLOWEST: f32 = 10.0;
            let speed = self.speed;
            if speed == 0.0 {
                return None;
            }
            let kept = (-DECAY * dt).exp();
            let velocity = speed * kept;
            let moving = velocity.abs() >= SLOWEST;
            self.speed = if moving { velocity } else { 0.0 };
            Some(Step {
                distance: speed * (1.0 - kept) / DECAY,
                velocity,
                moving,
            })
        }
    }
}
