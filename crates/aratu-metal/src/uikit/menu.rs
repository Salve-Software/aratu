//! The system's edit menu.

use std::cell::{Cell, RefCell};

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, rc::Allocated};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};

use super::view::AratuView;
use super::{VIEW, editor};
use crate::host::notify_host;
#[cfg(hosted)]
use crate::host::turns::Kept;

const ARROW_DOWN: isize = 2;

struct Shown {
    interaction: Retained<AnyObject>,
    configuration: Retained<AnyObject>,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
    static AREA: Cell<[f32; 4]> = const { Cell::new([0.0; 4]) };
}

#[cfg(hosted)]
pub(super) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&SHOWN, None);
    kept.cell(&AREA, [0.0; 4]);
}

/// Shows the menu next to an area of the view. Must run on the main thread.
pub fn show_menu(area: [f32; 4]) {
    let Some(view) = VIEW.with_borrow(Clone::clone) else {
        return;
    };
    let Some((field, interaction)) = editor::field_and_menu(&view) else {
        return;
    };
    AREA.set(area);
    let area = area_in(&field);
    let point = CGPoint {
        x: area.origin.x + area.size.width / 2.0,
        y: area.origin.y,
    };
    // SAFETY: UIKit methods with these signatures, called on the main thread.
    unsafe {
        let configuration: Retained<AnyObject> = msg_send![
            class!(UIEditMenuConfiguration),
            configurationWithIdentifier: Option::<&AnyObject>::None,
            sourcePoint: point
        ];
        SHOWN.set(Some(Shown {
            interaction: interaction.clone(),
            configuration: configuration.clone(),
        }));
        let _: () = msg_send![&*configuration, setPreferredArrowDirection: ARROW_DOWN];
        let _: () = msg_send![&*interaction, presentEditMenuWithConfiguration: &*configuration];
    }
}

/// Hides the menu, if it is shown. Must run on the main thread.
pub fn hide_menu() {
    if let Some(shown) = SHOWN.take() {
        // SAFETY: `UIEditMenuInteraction` has `dismissMenu`, which takes nothing.
        let _: () = unsafe { msg_send![&*shown.interaction, dismissMenu] };
    }
}

pub(super) fn add_interaction(field: &AnyObject, view: &AratuView) -> Option<Retained<AnyObject>> {
    // SAFETY: the view implements `UIEditMenuInteractionDelegate`, and the field is a `UIView`.
    unsafe {
        let new: Allocated<AnyObject> = msg_send![class!(UIEditMenuInteraction), alloc];
        let new: Option<Retained<AnyObject>> = msg_send![new, initWithDelegate: view];
        let new = new?;
        let _: () = msg_send![field, addInteraction: &*new];
        Some(new)
    }
}

fn area_in(field: &AnyObject) -> CGRect {
    let [x, y, width, height] = AREA.get().map(CGFloat::from);
    let area = CGRect {
        origin: CGPoint { x, y },
        size: CGSize { width, height },
    };
    // SAFETY: `UIView` has `superview` and this conversion between views of one window.
    unsafe {
        let view: Option<Retained<AnyObject>> = msg_send![field, superview];
        msg_send![field, convertRect: area, fromView: view.as_deref()]
    }
}

pub(super) fn target_rect(interaction: &AnyObject) -> CGRect {
    // SAFETY: an interaction has the `view` it was added to, or nil.
    let field: Option<Retained<AnyObject>> = unsafe { msg_send![interaction, view] };
    field.map_or(CGRect::default(), |field| area_in(&field))
}

pub(super) fn dismissed(configuration: &AnyObject) {
    let ours = SHOWN.with_borrow(|shown| {
        let shown = shown.as_ref();
        shown.is_some_and(|shown| std::ptr::eq(&raw const *shown.configuration, configuration))
    });
    if ours {
        SHOWN.set(None);
        notify_host(|host| host.menu_closed());
    }
}
