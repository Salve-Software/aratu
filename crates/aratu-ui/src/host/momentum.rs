#[cfg(target_os = "android")]
use super::fling::Fling;

const SPRING_RATE: f32 = 25.0;
const ARRIVAL_DISTANCE: f32 = 0.25;
const ARRIVAL_SPEED: f32 = 5.0;

#[derive(Clone, Copy)]
struct Arrival {
    away: f32,
    speed: f32,
    goal: Option<Goal>,
}

// An offset may be farther away than it was: the end of rows, as they are measured or more come. One
// that is asked for along with those rows waits until they are there.
#[derive(Clone, Copy)]
struct Goal {
    offset: f64,
    waits: bool,
}

impl Arrival {
    fn after(self, elapsed: f32) -> Self {
        let rate = self.speed + SPRING_RATE * self.away;
        let fade = (-SPRING_RATE * elapsed).exp();
        let away = self.away + rate * elapsed;
        Self {
            away: away * fade,
            speed: (rate - SPRING_RATE * away) * fade,
            ..self
        }
    }

    fn is_there(self) -> bool {
        self.away.abs() < ARRIVAL_DISTANCE && self.speed.abs() < ARRIVAL_SPEED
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
    toward: Option<Arrival>,
}

pub(super) struct MomentumStep {
    pub(super) distance: f32,
    pub(super) velocity: f32,
    pub(super) moving: bool,
}

impl Momentum {
    pub(super) fn toward(&mut self, by: f32, velocity: f32) -> bool {
        self.stop();
        let most = SPRING_RATE * by.abs();
        let speed = if velocity * by > 0.0 {
            velocity.clamp(-most, most)
        } else {
            velocity
        };
        self.toward = (by.abs() >= ARRIVAL_DISTANCE).then_some(Arrival {
            away: -by,
            speed,
            goal: None,
        });
        self.toward.is_some()
    }

    pub(super) fn go_to(&mut self, offset: f64) {
        self.stop();
        self.toward = Some(Arrival {
            away: 0.0,
            speed: 0.0,
            goal: Some(Goal {
                offset,
                waits: true,
            }),
        });
    }

    pub(super) fn aim(&mut self, distance_to: impl FnOnce(f64) -> f64) {
        if let Some(arrival) = &mut self.toward
            && let Some(goal) = arrival.goal
        {
            arrival.away = -distance_to(goal.offset) as f32;
        }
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
        if let Some(arrival) = &mut self.toward
            && let Some(goal) = &mut arrival.goal
            && std::mem::take(&mut goal.waits)
        {
            return Some(MomentumStep {
                distance: 0.0,
                velocity: 0.0,
                moving: true,
            });
        }
        if let Some(before) = self.toward {
            let now = before.after(dt);
            let there = now.is_there();
            self.toward = (!there).then_some(now);
            return Some(MomentumStep {
                distance: if there {
                    -before.away
                } else {
                    now.away - before.away
                },
                velocity: if there { 0.0 } else { now.speed },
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
