use super::fling::Fling;
use crate::system::{System, system};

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

#[derive(Clone)]
enum Way {
    AsOnAndroid(Fling),
    AsOnApple { speed: f32, slowest: f32 },
}

#[derive(Clone, Default)]
pub(super) struct Momentum {
    way: Option<Way>,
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
        const SLOWEST: f32 = 10.0;
        self.way = if system() == System::Android {
            Fling::new(velocity, speed).map(Way::AsOnAndroid)
        } else {
            (velocity != 0.0).then(|| Way::AsOnApple {
                speed: velocity,
                slowest: SLOWEST * (velocity / speed).abs(),
            })
        };
        self.way.is_some()
    }

    pub(super) fn is_moving(&self) -> bool {
        self.toward.is_some() || self.way.is_some()
    }

    pub(super) fn stop(&mut self) -> bool {
        let toward = self.toward.take().is_some();
        self.way.take().is_some() || toward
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
        let step = match self.way.as_mut()? {
            Way::AsOnAndroid(fling) => {
                let (distance, velocity, moving) = fling.advance(dt);
                MomentumStep {
                    distance,
                    velocity,
                    moving,
                }
            }
            Way::AsOnApple { speed, slowest } => {
                const DECAY: f32 = 2.002;
                let kept = (-DECAY * dt).exp();
                let velocity = *speed * kept;
                let distance = *speed * (1.0 - kept) / DECAY;
                *speed = velocity;
                MomentumStep {
                    distance,
                    velocity,
                    moving: velocity.abs() >= *slowest,
                }
            }
        };
        if !step.moving {
            self.way = None;
        }
        Some(step)
    }
}
