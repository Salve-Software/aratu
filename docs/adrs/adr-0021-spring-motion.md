# ADR-0021: Spring motion and frame publication

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

---

## Context

Animations can outlive the row that started them. A user can tap again while a transition
is moving. The first tick after a long idle period includes time before the tap. Publishing
each signal separately also lets an effect observe a mixture of old and new frame values.

## Decision

Evaluate a damped oscillator from its initial displacement, initial velocity and elapsed time.
`Spring::new` accepts positive finite frequency in Hz and damping ratio. The default is 3 Hz
and 0.8. Solve the underdamped, critical and overdamped cases separately in double precision.
For overdamping, use the two decaying exponentials directly to avoid overflow. The spring
ends exactly at its target once displacement is below 0.0001 and speed below 0.001 per second.

`spring` carries the previous velocity into a new target, including the derivative of a cubic
ease. `stop_animation` keeps the current value. On the first frame cap elapsed time by the
time since scheduling. Later frames use the shell delta. Discard animations for disposed
signals. Publish all changes in a reactive batch so effects run after the queue borrow ends.

## Alternatives Considered

- A fixed-step integrator requires a catch-up policy on missed frames.
- Starting each spring at rest introduces a velocity discontinuity when retargeted.
- Writing each value after copying it to a temporary vector allocated every active frame
  and allowed observers to see a partially updated frame.

## Consequences

The spring assumes linear damping and a constant target between requests. It evaluates
transcendental functions on the UI thread. Absolute stopping thresholds apply to every unit.
Applications should pick signal units accordingly. The tests compare a single long step to
thirty shorter steps, cover overshoot, cancellation and scope disposal, and inject a synthetic
first frame after idle.

## Prior Art

- [Damped Springs](https://www.ryanjuckett.com/damped-springs/), by Ryan Juckett: the oscillator
  solved for its three cases, so that a step of any length ends on the same curve.
- [Animate with springs](https://developer.apple.com/videos/play/wwdc2023/10158/), WWDC 2023: a
  spring may begin with any speed, so what is taken over by one goes on without a jerk.

## References

- ADR-0006, ADR-0012
- `crates/aratu-ui/src/animation.rs`, `crates/aratu-ui/src/spring.rs`
