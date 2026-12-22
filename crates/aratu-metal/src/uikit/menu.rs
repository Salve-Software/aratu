//! The system's menu over the text being edited, whose actions UIKit carries out in the editor.

use std::cell::{Cell, RefCell};

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, rc::Allocated};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};

use super::surface::Surface;
use super::{VIEW, editor};
use crate::host::tell;

/// `UIEditMenuArrowDirectionDown`: the menu goes above what it is about, if there is room.
const ARROW_DOWN: isize = 2;

/// A menu that is shown: the interaction it came from, and its configuration.
struct Shown {
    interaction: Retained<AnyObject>,
    configuration: Retained<AnyObject>,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
    static AREA: Cell<[f32; 4]> = const { Cell::new([0.0; 4]) };
}

/// Shows the menu next to an area of the view, in place of one shown before; on the main thread.
pub fn show_menu(area: [f32; 4]) {
    let Some(view) = VIEW.with_borrow(Clone::clone) else {
        return;
    };
    let Some((field, interaction)) = editor::menu(&view) else {
        return;
    };
    AREA.set(area);
    let area = area_in(&field);
    let point = CGPoint {
        x: area.origin.x + area.size.width / 2.0,
        y: area.origin.y,
    };
    // SAFETY: `UIEditMenuConfiguration` has this constructor, which takes a copyable identifier
    // or nil and a point in the view, and this setter, which takes one of its arrow directions;
    // the interaction presents such a configuration.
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

/// Puts the menu away, if one is shown; on the main thread.
pub fn hide_menu() {
    if let Some(shown) = SHOWN.take() {
        // SAFETY: `UIEditMenuInteraction` has `dismissMenu`, which takes nothing.
        let _: () = unsafe { msg_send![&*shown.interaction, dismissMenu] };
    }
}

/// An interaction that shows menus over `field` and tells `view` of them.
pub(super) fn interaction(field: &AnyObject, view: &Surface) -> Option<Retained<AnyObject>> {
    // SAFETY: the initializer takes a delegate, which the view is, and `UIView`, which the field
    // is, takes the result as an interaction.
    unsafe {
        let new: Allocated<AnyObject> = msg_send![class!(UIEditMenuInteraction), alloc];
        let new: Option<Retained<AnyObject>> = msg_send![new, initWithDelegate: view];
        let new = new?;
        let _: () = msg_send![field, addInteraction: &*new];
        Some(new)
    }
}

/// What the menu is about, which it leaves uncovered, in the coordinates of a view inside ours.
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

/// The same for the menu of an interaction, whose view is the field.
pub(super) fn target(interaction: &AnyObject) -> CGRect {
    // SAFETY: an interaction has the `view` it was added to, or nil.
    let field: Option<Retained<AnyObject>> = unsafe { msg_send![interaction, view] };
    field.map_or(CGRect::default(), |field| area_in(&field))
}

/// UIKit is putting a menu away: passed on when it is the one shown and nobody here asked for it.
pub(super) fn dismissed(configuration: &AnyObject) {
    let ours = SHOWN.with_borrow(|shown| {
        let shown = shown.as_ref();
        shown.is_some_and(|shown| std::ptr::eq(&*shown.configuration, configuration))
    });
    if ours {
        SHOWN.set(None);
        tell(|host| host.menu_closed());
    }
}
