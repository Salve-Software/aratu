// Where thread locals are not native, the macro's own expansion trips this lint on an
// initializer that is already `const`.
#![cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local))]

use std::cell::RefCell;

use aratu_reactive::{Signal, untrack};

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

/// Moves every animation `dt` seconds on; `true` while one is still running. The signals are
/// written after the list is let go: what reads them may start an animation.
pub(crate) fn advance(dt: f32) -> bool {
    let steps: Vec<(Signal<f32>, f32)> = RUNNING.with_borrow_mut(|running| {
        let mut steps = Vec::with_capacity(running.len());
        running.retain_mut(|animation| {
            animation.elapsed += dt;
            let done = animation.elapsed >= animation.seconds;
            let value = match done {
                true => animation.to,
                false => {
                    let left = 1.0 - animation.elapsed / animation.seconds;
                    animation.from + (animation.to - animation.from) * (1.0 - left.powi(3))
                }
            };
            steps.push((animation.signal, value));
            !done
        });
        steps
    });
    for (signal, value) in steps {
        signal.set(value);
    }
    running()
}

#[cfg(test)]
mod tests {
    use aratu_reactive::signal;

    use super::*;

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
