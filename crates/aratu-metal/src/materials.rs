//! The materials of the system: views that show what is under them blurred, or through glass.

use std::cell::{Cell, OnceCell};

use aratu_scene::{Material, MaterialKind, Rgba};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_core_graphics::CGColor;

use crate::boxes::Rounding;
use crate::native_views::system::{View, plain_view};
use crate::native_views::{FLEXIBLE_SIZE, add_subview, layer_of};

fn is_glass(kind: MaterialKind) -> bool {
    matches!(kind, MaterialKind::Glass | MaterialKind::ClearGlass) && system::has_glass()
}

pub(crate) struct MaterialView {
    view: Retained<View>,
    wash: OnceCell<Retained<View>>,
    shown: Cell<Material>,
    main: MainThreadMarker,
}

impl MaterialView {
    pub(crate) fn new(material: Material, main: MainThreadMarker) -> Self {
        let made = Self {
            view: system::view_for(is_glass(material.kind), main),
            wash: OnceCell::new(),
            shown: Cell::new(material),
            main,
        };
        made.apply(material);
        made
    }

    pub(crate) fn view(&self) -> &View {
        &self.view
    }

    pub(crate) fn try_show(&self, material: Material) -> bool {
        let before = self.shown.get();
        if is_glass(before.kind) != is_glass(material.kind) {
            return false;
        }
        if before != material {
            self.shown.set(material);
            self.apply(material);
        }
        true
    }

    fn apply(&self, material: Material) {
        if is_glass(material.kind) {
            return system::show_glass(&self.view, material);
        }
        system::show_blur(&self.view, material.kind);
        if material.tint.is_some() || self.wash.get().is_some() {
            let wash = self.wash.get_or_init(|| {
                let wash = plain_view(self.main);
                add_subview(&system::inside(&self.view), &wash, FLEXIBLE_SIZE);
                wash
            });
            let color = material.tint.map(channels);
            let color =
                color.map(|[red, green, blue, alpha]| CGColor::new_srgb(red, green, blue, alpha));
            layer_of(wash).setBackgroundColor(color.as_deref());
        }
    }

    pub(crate) fn round(&self, before: Rounding, now: Rounding) {
        if is_glass(self.shown.get().kind) {
            system::round_glass(&self.view, now);
        } else {
            system::round_blur(&self.view, before, now);
        }
    }
}

fn channels(Rgba(color): Rgba) -> [f64; 4] {
    color.map(|channel| f64::from(channel) / 255.0)
}

#[cfg(target_os = "ios")]
mod system {
    use aratu_scene::Corners;
    use objc2::rc::Allocated;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{class, msg_send};

    use super::{
        MainThreadMarker, Material, MaterialKind, Retained, Rgba, Rounding, View, layer_of,
    };
    use crate::boxes::{clamp_radius, set_rounding};

    fn glass_class() -> Option<&'static AnyClass> {
        AnyClass::get(c"UIGlassEffect")
    }

    pub(super) fn has_glass() -> bool {
        glass_class().is_some()
    }

    pub(super) fn view_for(_: bool, _: MainThreadMarker) -> Retained<View> {
        // SAFETY: a plain effect view, created on the main thread.
        unsafe {
            let view: Allocated<View> = msg_send![class!(UIVisualEffectView), alloc];
            msg_send![view, initWithEffect: None::<&AnyObject>]
        }
    }

    pub(super) fn inside(view: &View) -> Retained<View> {
        // SAFETY: the view is a `UIVisualEffectView`, which has it.
        unsafe { msg_send![view, contentView] }
    }

    pub(super) fn show_glass(view: &View, material: Material) {
        let Some(class) = glass_class() else {
            return;
        };
        let style = isize::from(material.kind == MaterialKind::ClearGlass);
        let tint = material.tint.map(color);
        // SAFETY: the class was found, and has both messages, and the view is a `UIVisualEffectView`.
        unsafe {
            let effect: Retained<AnyObject> = msg_send![class, effectWithStyle: style];
            let _: () = msg_send![&*effect, setTintColor: tint.as_deref()];
            let _: () = msg_send![view, setEffect: &*effect];
        }
    }

    pub(super) fn show_blur(view: &View, kind: MaterialKind) {
        let style = match kind {
            MaterialKind::UltraThin | MaterialKind::ClearGlass => 6_isize,
            MaterialKind::Thin => 7,
            MaterialKind::Regular | MaterialKind::Glass => 8,
            MaterialKind::Thick => 9,
            MaterialKind::Bar => 10,
        };
        // SAFETY: these are styles since iOS 13, and the view is a `UIVisualEffectView`.
        unsafe {
            let effect: Retained<AnyObject> =
                msg_send![class!(UIBlurEffect), effectWithStyle: style];
            let _: () = msg_send![view, setEffect: &*effect];
        }
    }

    fn color(color: Rgba) -> Retained<AnyObject> {
        let [red, green, blue, alpha] = super::channels(color);
        // SAFETY: `UIColor` has this constructor.
        unsafe {
            msg_send![class!(UIColor), colorWithRed: red, green: green, blue: blue, alpha: alpha]
        }
    }

    fn fixed_radius(class: &AnyClass, radius: f64) -> Retained<AnyObject> {
        // SAFETY: the class is `UICornerRadius`, which has this constructor.
        unsafe { msg_send![class, fixedRadius: radius] }
    }

    // A layer that cuts would cut the light along the edge of the glass too.
    pub(super) fn round_glass(view: &View, now: Rounding) {
        let (Some(radius), Some(corners)) = (
            AnyClass::get(c"UICornerRadius"),
            AnyClass::get(c"UICornerConfiguration"),
        ) else {
            return;
        };
        let side = clamp_radius(now.radius, now.of);
        let of = |corner: Corners| {
            let is_round = now.corners.contains(corner);
            is_round.then(|| fixed_radius(radius, side))
        };
        let radii = [
            Corners::TOP_LEFT,
            Corners::TOP_RIGHT,
            Corners::BOTTOM_LEFT,
            Corners::BOTTOM_RIGHT,
        ];
        let [top_left, top_right, bottom_left, bottom_right] = radii.map(of);
        // SAFETY: the class was found, and has this constructor, and views have the setter with it.
        unsafe {
            let look: Retained<AnyObject> = msg_send![
                corners,
                configurationWithTopLeftRadius: top_left.as_deref(),
                topRightRadius: top_right.as_deref(),
                bottomLeftRadius: bottom_left.as_deref(),
                bottomRightRadius: bottom_right.as_deref(),
            ];
            let _: () = msg_send![view, setCornerConfiguration: &*look];
        }
    }

    pub(super) fn round_blur(view: &View, before: Rounding, now: Rounding) {
        let layer = layer_of(view);
        set_rounding(&layer, before, now);
        layer.setMasksToBounds(now.radius > 0.0);
    }
}

#[cfg(target_os = "macos")]
mod system {
    use objc2::rc::Allocated;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{Message, class, msg_send};

    use super::{
        MainThreadMarker, Material, MaterialKind, Retained, Rgba, Rounding, View, layer_of,
    };
    use crate::boxes::{clamp_radius, set_rounding};

    // Blurs what is in the window, and not what is behind it.
    const WITHIN_WINDOW: isize = 1;

    fn glass_class() -> Option<&'static AnyClass> {
        AnyClass::get(c"NSGlassEffectView")
    }

    pub(super) fn has_glass() -> bool {
        glass_class().is_some()
    }

    pub(super) fn view_for(is_glass: bool, _: MainThreadMarker) -> Retained<View> {
        let glass = glass_class().filter(|_| is_glass);
        let class = glass.unwrap_or_else(|| class!(NSVisualEffectView));
        // SAFETY: both are views, created on the main thread, and a blur has this setter.
        unsafe {
            let view: Allocated<View> = msg_send![class, alloc];
            let view: Retained<View> = msg_send![view, init];
            view.setWantsLayer(true);
            if glass.is_none() {
                let _: () = msg_send![&*view, setBlendingMode: WITHIN_WINDOW];
            }
            view
        }
    }

    fn color(color: Rgba) -> Retained<AnyObject> {
        let [red, green, blue, alpha] = super::channels(color);
        // SAFETY: `NSColor` has this constructor.
        unsafe {
            msg_send![class!(NSColor), colorWithSRGBRed: red, green: green, blue: blue, alpha: alpha]
        }
    }

    pub(super) fn inside(view: &View) -> Retained<View> {
        view.retain()
    }

    pub(super) fn show_glass(view: &View, material: Material) {
        let style = isize::from(material.kind == MaterialKind::ClearGlass);
        let tint = material.tint.map(color);
        // SAFETY: the view is an `NSGlassEffectView`, which has both.
        unsafe {
            let _: () = msg_send![view, setStyle: style];
            let _: () = msg_send![view, setTintColor: tint.as_deref()];
        }
    }

    pub(super) fn show_blur(view: &View, kind: MaterialKind) {
        let material = match kind {
            MaterialKind::Bar => 10_isize,
            MaterialKind::UltraThin | MaterialKind::ClearGlass => 15,
            MaterialKind::Thin => 6,
            MaterialKind::Regular | MaterialKind::Glass => 5,
            MaterialKind::Thick => 11,
        };
        // SAFETY: the view is an `NSVisualEffectView`, which has it.
        let _: () = unsafe { msg_send![view, setMaterial: material] };
    }

    pub(super) fn round_glass(view: &View, now: Rounding) {
        let radius = clamp_radius(now.radius, now.of);
        // SAFETY: the view is an `NSGlassEffectView`, which has it.
        let _: () = unsafe { msg_send![view, setCornerRadius: radius] };
    }

    pub(super) fn round_blur(view: &View, before: Rounding, now: Rounding) {
        let layer = layer_of(view);
        set_rounding(&layer, before, now);
        layer.setMasksToBounds(now.radius > 0.0);
    }
}
