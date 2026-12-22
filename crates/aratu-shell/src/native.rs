//! Views of the system's that an app puts among what it draws.

#[cfg(target_os = "android")]
pub use aratu_android::NativeView;
#[cfg(target_vendor = "apple")]
pub use aratu_metal::NativeView;

/// A view of the system's: nothing, on one where the shell shows none.
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
#[derive(Debug, Default)]
pub struct NativeView(());

#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
impl NativeView {
    /// Has `around` call, once, what makes the view.
    pub fn within(self, _around: impl FnOnce(&mut dyn FnMut()) + 'static) -> Self {
        self
    }
}

/// The number a guest of the scene has, and the view that came with it; none as it leaves.
pub(crate) type News = (u32, Option<NativeView>);
