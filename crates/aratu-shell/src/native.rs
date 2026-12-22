#[cfg(target_os = "android")]
pub use aratu_android::NativeView;
#[cfg(target_vendor = "apple")]
pub use aratu_metal::NativeView;

/// A native view. This platform has none.
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
#[derive(Debug, Default)]
pub struct NativeView(());

#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
impl NativeView {
    /// Runs the creation of the view inside `_around`.
    pub fn within(self, _around: impl FnOnce(&mut dyn FnMut()) + 'static) -> Self {
        self
    }
}

pub(crate) type NativeViewChange = (u32, Option<NativeView>);
