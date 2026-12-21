#[cfg(target_os = "android")]
use super::fling::Fling;

#[derive(Clone, Default)]
pub(super) struct Momentum {
    #[cfg(target_os = "android")]
    fling: Option<Fling>,
    #[cfg(not(target_os = "android"))]
    speed: f32,
}

pub(super) struct Step {
    pub(super) distance: f32,
    pub(super) velocity: f32,
    pub(super) moving: bool,
}

impl Momentum {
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
        #[cfg(target_os = "android")]
        {
            self.fling.take().is_some()
        }
        #[cfg(not(target_os = "android"))]
        {
            std::mem::take(&mut self.speed) != 0.0
        }
    }

    pub(super) fn advance(&mut self, dt: f32) -> Option<Step> {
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
