use aratu_scene::Material;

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

/// Whether the system has materials to show behind elements.
pub const HAS_MATERIALS: bool = cfg!(target_vendor = "apple");

/// Returns a view with a material of the system, if it has them.
pub fn view_of_material(material: Material) -> Option<NativeView> {
    #[cfg(target_vendor = "apple")]
    return Some(NativeView::of_material(material));
    #[cfg(not(target_vendor = "apple"))]
    {
        let _ = material;
        None
    }
}

pub(crate) type NativeViewChange = (u32, Option<NativeView>);
