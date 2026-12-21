//! Tells when the compositor has gone past a commit, which Core Animation does not say.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFRetained, CFType};
use objc2_io_surface::IOSurfaceRef;
use objc2_quartz_core::CALayer;

use crate::surface::bgra_surface;

/// A hidden layer showing one of two tiny surfaces: the other is in use until the swap is seen.
pub(crate) struct Fence {
    layer: Retained<CALayer>,
    surfaces: [CFRetained<IOSurfaceRef>; 2],
    shown: usize,
}

impl Fence {
    pub(crate) fn new(root: &CALayer) -> Option<Self> {
        let layer = CALayer::new();
        layer.setHidden(true);
        root.addSublayer(&layer);
        let mut fence = Self {
            layer,
            surfaces: [bgra_surface(1, 1)?, bgra_surface(1, 1)?],
            shown: 1,
        };
        fence.swap();
        Some(fence)
    }

    /// Asks to be told when the compositor shows the commit being made, if it got to the last one.
    pub(crate) fn raise(&mut self) -> bool {
        let seen = self.surfaces[self.shown].is_in_use();
        if seen {
            self.swap();
        }
        seen
    }

    fn swap(&mut self) {
        self.shown = 1 - self.shown;
        let contents: &CFType = &self.surfaces[self.shown];
        let contents: &AnyObject = contents.as_ref();
        // SAFETY: an `IOSurface` is one of the object types a layer accepts as its contents.
        unsafe { self.layer.setContents(Some(contents)) };
    }

    /// Whether the compositor no longer reads anything that commit took out of sight.
    pub(crate) fn is_passed(&self) -> bool {
        !self.surfaces[1 - self.shown].is_in_use()
    }
}
