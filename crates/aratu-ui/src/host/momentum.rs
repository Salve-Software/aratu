#[cfg(target_os = "android")]
use super::fling::Fling;

const PAGE_SPRING_RATE: f32 = 25.0;
const ARRIVAL_DISTANCE: f32 = 0.25;
const ARRIVAL_SPEED: f32 = 5.0;

#[derive(Clone, Copy)]
struct PageSettle {
    from: f32,
    speed: f32,
    elapsed: f32,
}

impl PageSettle {
    fn at(self, elapsed: f32) -> (f32, f32) {
        let rate = self.speed + PAGE_SPRING_RATE * self.from;
        let fade = (-PAGE_SPRING_RATE * elapsed).exp();
        let away = (self.from + rate * elapsed) * fade;
        (
            away,
            (rate - PAGE_SPRING_RATE * (self.from + rate * elapsed)) * fade,
        )
    }
}

#[derive(Clone, Default)]
pub(super) struct Momentum {
    #[cfg(target_os = "android")]
    fling: Option<Fling>,
    #[cfg(not(target_os = "android"))]
    speed: f32,
    #[cfg(not(target_os = "android"))]
    slowest: f32,
    toward: Option<PageSettle>,
}

pub(super) struct MomentumStep {
    pub(super) distance: f32,
    pub(super) velocity: f32,
    pub(super) moving: bool,
}

impl Momentum {
    pub(super) fn toward(&mut self, by: f32, velocity: f32) -> bool {
        self.stop();
        let most = PAGE_SPRING_RATE * by.abs();
        let speed = if velocity * by > 0.0 {
            velocity.clamp(-most, most)
        } else {
            velocity
        };
        self.toward = (by.abs() >= ARRIVAL_DISTANCE).then_some(PageSettle {
            from: -by,
            speed,
            elapsed: 0.0,
        });
        self.toward.is_some()
    }

    // The velocity may be a part of a movement both ways, of this speed, and ends when that does.
    pub(super) fn start(&mut self, velocity: f32, speed: f32) -> bool {
        #[cfg(target_os = "android")]
        {
            self.fling = Fling::new(velocity, speed);
            self.fling.is_some()
        }
        #[cfg(not(target_os = "android"))]
        {
            const SLOWEST: f32 = 10.0;
            self.speed = velocity;
            self.slowest = SLOWEST * (velocity / speed).abs();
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

    pub(super) fn advance(&mut self, dt: f32) -> Option<MomentumStep> {
        if let Some(toward) = &mut self.toward {
            let (before, _) = toward.at(toward.elapsed);
            toward.elapsed += dt;
            let (away, velocity) = toward.at(toward.elapsed);
            let there = away.abs() < ARRIVAL_DISTANCE && velocity.abs() < ARRIVAL_SPEED;
            if there {
                self.toward = None;
            }
            return Some(MomentumStep {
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
            Some(MomentumStep {
                distance,
                velocity,
                moving,
            })
        }
        #[cfg(not(target_os = "android"))]
        {
            const DECAY: f32 = 2.002;
            let speed = self.speed;
            if speed == 0.0 {
                return None;
            }
            let kept = (-DECAY * dt).exp();
            let velocity = speed * kept;
            let moving = velocity.abs() >= self.slowest;
            self.speed = if moving { velocity } else { 0.0 };
            Some(MomentumStep {
                distance: speed * (1.0 - kept) / DECAY,
                velocity,
                moving,
            })
        }
    }
}
