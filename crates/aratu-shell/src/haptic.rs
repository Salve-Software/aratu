/// A vibration that goes with something the user did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Haptic {
    Selection,
    Light,
    Medium,
    Heavy,
    Success,
    Warning,
    Error,
}

/// Plays a vibration, on phones that can and whose user allows it.
pub fn haptic(haptic: Haptic) {
    #[cfg(target_os = "ios")]
    match haptic {
        Haptic::Selection => haptics::selection_changed(),
        Haptic::Light => haptics::impact(0),
        Haptic::Medium => haptics::impact(1),
        Haptic::Heavy => haptics::impact(2),
        Haptic::Success => haptics::notification(0),
        Haptic::Warning => haptics::notification(1),
        Haptic::Error => haptics::notification(2),
    }
    #[cfg(target_os = "android")]
    aratu_android::perform_haptic(feedback_constant(haptic));
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let _ = haptic;
}

#[cfg(target_os = "ios")]
use aratu_metal::uikit::haptics;

// `HapticFeedbackConstants` that Android 11 already has.
#[cfg(target_os = "android")]
fn feedback_constant(haptic: Haptic) -> i32 {
    const LONG_PRESS: i32 = 0;
    const VIRTUAL_KEY: i32 = 1;
    const CLOCK_TICK: i32 = 4;
    const CONTEXT_CLICK: i32 = 6;
    const CONFIRM: i32 = 16;
    const REJECT: i32 = 17;
    match haptic {
        Haptic::Selection => CLOCK_TICK,
        Haptic::Light => CONTEXT_CLICK,
        Haptic::Medium => VIRTUAL_KEY,
        Haptic::Heavy => LONG_PRESS,
        Haptic::Success => CONFIRM,
        Haptic::Warning | Haptic::Error => REJECT,
    }
}
