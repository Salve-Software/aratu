// Where thread locals are not native, the macro's own expansion trips this lint on an
// initializer that is already `const`.
#![cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local))]

use std::cell::RefCell;

use aratu_reactive::{Signal, batch, untrack};

struct Animation {
    signal: Signal<f32>,
    from: f32,
    to: f32,
    elapsed: f32,
    seconds: f32,
}

thread_local! {
    static RUNNING: RefCell<Vec<Animation>> = const { RefCell::new(Vec::new()) };
}

/// Takes `signal` from the value it has to `to` in `seconds`, fast at first and slowing to a
/// stop. An animation already running on the signal gives way to this one.
pub fn animate(signal: Signal<f32>, to: f32, seconds: f32) {
    let from = untrack(|| signal.get());
    RUNNING.with_borrow_mut(|running| {
        running.retain(|animation| animation.signal != signal);
        running.push(Animation {
            signal,
            from,
            to,
            elapsed: 0.0,
            seconds,
        });
    });
}

pub(crate) fn running() -> bool {
    RUNNING.with_borrow(|running| !running.is_empty())
}

/// Publish one frame after releasing the queue so effects can schedule the next frame.
pub(crate) fn advance(dt: f32) -> bool {
    if !running() {
        return false;
    }
    batch(|| {
        RUNNING.with_borrow_mut(|running| {
            running.retain_mut(|animation| {
                if !animation.signal.is_alive() {
                    return false;
                }
                animation.elapsed += dt;
                let done = animation.elapsed >= animation.seconds;
                let value = match done {
                    true => animation.to,
                    false => {
                        let left = 1.0 - animation.elapsed / animation.seconds;
                        animation.from + (animation.to - animation.from) * (1.0 - left.powi(3))
                    }
                };
                animation.signal.set(value);
                !done
            });
        })
    });
    running()
}

#[cfg(test)]
mod tests {
    use aratu_reactive::signal;

    use super::*;

    #[test]
    fn an_effect_sees_one_complete_frame_and_can_start_another_animation() {
        let first = signal(0.0);
        let second = signal(0.0);
        let next = signal(0.0);
        aratu_reactive::effect(move || {
            let pair = (first.get(), second.get());
            assert_eq!(pair.0, pair.1, "no intermediate frame");
            if pair.0 == 1.0 {
                animate(next, 1.0, 0.5);
            }
        });
        animate(first, 1.0, 0.5);
        animate(second, 1.0, 0.5);
        assert!(advance(0.5));
        assert_eq!(next.get(), 0.0);
        assert!(!advance(0.5));
        assert_eq!(next.get(), 1.0);
    }

    #[test]
    fn unmounting_a_subtree_stops_its_animations() {
        let (owner, value) = aratu_reactive::scope(|| signal(0.0));
        animate(value, 10.0, 2.0);
        owner.dispose();
        assert!(!advance(0.1));
    }

    #[test]
    fn one_write_can_dispose_a_later_target_in_the_same_frame() {
        let first = signal(0.0);
        let (owner, second) = aratu_reactive::scope(|| signal(0.0));
        aratu_reactive::effect(move || {
            if first.get() > 0.0 {
                owner.dispose();
            }
        });
        animate(first, 1.0, 0.1);
        animate(second, 1.0, 0.1);
        assert!(!advance(0.1));
        assert!(!second.is_alive());
    }

    #[test]
    fn an_animation_slows_into_its_target_and_ends_on_it() {
        let value = signal(10.0_f32);
        animate(value, 110.0, 1.0);
        assert_eq!(value.get(), 10.0, "nothing moves before a frame");

        assert!(advance(0.5));
        assert_eq!(
            value.get(),
            97.5,
            "seven eighths of the way at half the time"
        );
        assert!(advance(0.25));
        let near = value.get();
        assert!(near > 97.5 && near < 110.0);

        assert!(!advance(0.5), "past its time, it is over");
        assert_eq!(value.get(), 110.0);
        assert!(!running());
    }

    #[test]
    fn a_new_animation_on_a_signal_takes_over_from_where_it_is() {
        let value = signal(0.0_f32);
        animate(value, 100.0, 1.0);
        advance(0.5);
        let halfway = value.get();

        animate(value, 0.0, 1.0);
        advance(1.0);

        assert_eq!(value.get(), 0.0);
        assert!(
            halfway > 0.0 && !running(),
            "one animation ran to its end, not two"
        );
    }
}
