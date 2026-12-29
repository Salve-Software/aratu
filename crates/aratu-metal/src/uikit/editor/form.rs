//! The fields that UIKit may fill in. Each has a native one of its own, as UIKit looks in the window for those
//! that belong together, fills in all of them, and offers to save the password of one that leaves it.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Once;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSString;

use super::super::notifications::observe;
use super::super::{FieldTraits, VIEW, app_of, hidden_keyboard};
use super::{CURRENT, Editor, await_row, is_current};
#[cfg(hosted)]
use crate::host::turns::Kept;
use crate::host::{FieldText, notify_host};

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    static UITextFieldTextDidChangeNotification: &'static NSString;
}

/// A field that UIKit may fill in, with the number that its traits have.
#[derive(Clone, Debug, PartialEq)]
pub struct FormField {
    pub traits: FieldTraits,
    pub frame: [f32; 4],
    pub text: String,
    pub is_enabled: bool,
}

static IS_OBSERVED: Once = Once::new();

struct Member {
    number: u32,
    editor: Rc<Editor>,
    is_enabled: bool,
}

thread_local! {
    static HOLDER: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
    static MEMBERS: RefCell<Vec<Member>> = const { RefCell::new(Vec::new()) };
    static DONE: RefCell<Vec<Member>> = const { RefCell::new(Vec::new()) };
    static IS_LED_BY_UIKIT: Cell<bool> = const { Cell::new(false) };
}

#[cfg(hosted)]
pub(super) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&HOLDER, None);
    kept.ref_cell(&MEMBERS, Vec::new());
    kept.ref_cell(&DONE, Vec::new());
    kept.cell(&IS_LED_BY_UIKIT, false);
}

/// Has a native field for each of these, and for no other one. Must run on the main thread.
pub fn show_form(fields: &[FormField]) {
    let is_gone = |member: &mut Member| {
        let mut numbers = fields.iter().map(|field| field.traits.number);
        numbers.all(|number| number != Some(member.number))
    };
    for member in take_members(is_gone) {
        member.editor.set_offers_to_save(false);
        member.editor.leave_window();
    }
    for field in fields {
        if let Some(editor) = member_for(field) {
            editor.go_on_as(field);
        }
    }
}

/// Sets the fields with these numbers aside, for `leave_done_fields`. Must run on the main thread.
pub fn end_form(numbers: &[u32]) {
    let done = take_members(|member| numbers.contains(&member.number));
    DONE.with_borrow_mut(|all| all.extend(done));
}

/// Takes the fields that are done out of the window. UIKit offers to save the password in them. It comes after
/// `edit` or `stop_editing`, so that none of them has the keyboard. Must run on the main thread.
pub fn leave_done_fields() {
    for member in DONE.take() {
        member.editor.leave_window();
    }
}

fn take_members(is_taken: impl FnMut(&mut Member) -> bool) -> Vec<Member> {
    MEMBERS.with_borrow_mut(|members| members.extract_if(.., is_taken).collect())
}

fn member_for(field: &FormField) -> Option<Rc<Editor>> {
    let number = field.traits.number?;
    let known = MEMBERS.with_borrow_mut(|members| {
        let member = members.iter_mut().find(|member| member.number == number)?;
        member.is_enabled = field.is_enabled;
        Some(Rc::clone(&member.editor))
    });
    known.or_else(|| {
        let view = VIEW.with_borrow(Clone::clone)?;
        let editor = Rc::new(Editor::new(&view, field.traits.uses_text_view())?);
        // SAFETY: both are views, and this is the main thread.
        let _: () = unsafe { msg_send![&*holder(&view), addSubview: &*editor.field] };
        let member = Member {
            number,
            editor: Rc::clone(&editor),
            is_enabled: field.is_enabled,
        };
        MEMBERS.with_borrow_mut(|members| members.push(member));
        Some(editor)
    })
}

// UIKit counts no field that is clear or hidden. A holder that cuts all of itself away shows nothing either.
fn holder(view: &AnyObject) -> Retained<AnyObject> {
    HOLDER.with_borrow_mut(|holder| {
        let made = holder.get_or_insert_with(|| {
            IS_OBSERVED.call_once(observe_what_is_filled_in);
            // SAFETY: `UIView` has these methods, and this is the main thread.
            unsafe {
                let holder: Retained<AnyObject> = msg_send![class!(UIView), new];
                let _: () = msg_send![&*holder, setClipsToBounds: true];
                let _: () = msg_send![view, addSubview: &*holder];
                holder
            }
        });
        made.clone()
    })
}

fn observe_what_is_filled_in() {
    let changed = RcBlock::new(|notification: NonNull<AnyObject>| {
        // SAFETY: the center passes a live `NSNotification`, whose object may be nil.
        let field: Option<Retained<AnyObject>> =
            unsafe { msg_send![notification.as_ref(), object] };
        if let Some(field) = field
            && let Some(_turn) = app_of(&field).begin_turn()
        {
            reports_itself(&field);
        }
    });
    // SAFETY: UIKit has this name.
    observe(unsafe { UITextFieldTextDidChangeNotification }, &changed);
}

fn with_member<T>(field: &AnyObject, f: impl FnOnce(&Member) -> T) -> Option<T> {
    MEMBERS.with_borrow(|members| {
        let mut members = members.iter();
        let is_it = |member: &&Member| std::ptr::eq(&raw const *member.editor.field, field);
        members.find(is_it).map(f)
    })
}

pub(super) fn editor_numbered(number: u32) -> Option<Rc<Editor>> {
    MEMBERS.with_borrow(|members| {
        let member = members.iter().find(|member| member.number == number)?;
        Some(Rc::clone(&member.editor))
    })
}

fn kind_of(field: &AnyObject) -> Option<FieldTraits> {
    let of_member = with_member(field, |member| member.editor.traits.get());
    let of_current = || CURRENT.with_borrow(|editor| editor.as_ref()?.traits.get());
    of_member.unwrap_or_else(of_current)
}

pub(super) fn has_new_password() -> bool {
    let is_new = |member: &Member| {
        member
            .editor
            .traits
            .get()?
            .content
            .map(|it| it == "new-password")
    };
    MEMBERS.with_borrow(|members| members.iter().any(|member| is_new(member) == Some(true)))
}

pub(super) fn has(field: &AnyObject) -> bool {
    with_member(field, |_| ()).is_some()
}

pub(super) fn is_open_to_uikit(field: &AnyObject) -> bool {
    with_member(field, |member| member.is_enabled) == Some(true)
}

pub(super) fn is_led_by_uikit() -> bool {
    IS_LED_BY_UIKIT.get()
}

pub(super) fn go_to(field: &AnyObject, go: impl FnOnce() -> bool) -> bool {
    let is_led = !hidden_keyboard::is_quiet() && has(field);
    let was_led = IS_LED_BY_UIKIT.replace(is_led);
    await_row(kind_of(field));
    let is_there = go();
    IS_LED_BY_UIKIT.set(was_led);
    if is_there && is_led && !is_current(field) {
        let app = app_of(field);
        DispatchQueue::main().exec_async(move || app.run_soon(follow_uikit));
    }
    is_there
}

fn follow_uikit() {
    let focused = MEMBERS.with_borrow(|members| {
        let focused = members.iter().find(|member| member.editor.has_focus())?;
        (!is_current(&focused.editor.field)).then_some(focused.number)
    });
    if let Some(number) = focused {
        notify_host(move |host| host.field_focused(number));
    }
}

pub(super) fn reports_itself(field: &AnyObject) -> bool {
    if is_current(field) {
        return false;
    }
    let changed = with_member(field, |member| {
        let text = member.editor.content().text;
        let before = member.editor.reported.replace(FieldText {
            text: text.clone(),
            ..FieldText::default()
        });
        (before.text != text).then_some((member.number, text))
    });
    let is_one = changed.is_some();
    if let Some((number, text)) = changed.flatten() {
        notify_host(move |host| host.field_filled(number, text));
    }
    is_one
}

impl Editor {
    fn go_on_as(&self, field: &FormField) {
        if is_current(&self.field) {
            return;
        }
        let kind = |traits: FieldTraits| (traits.content, traits.keyboard, traits.secure);
        if self.traits.get().map(kind) != Some(kind(field.traits)) {
            self.set_traits(field.traits);
        }
        self.set_frame(field.frame);
        if self.content().text == field.text {
            return;
        }
        self.reported.replace(FieldText {
            text: field.text.clone(),
            ..FieldText::default()
        });
        // SAFETY: both kinds of field have this setter.
        let _: () = unsafe { msg_send![&*self.field, setText: &*NSString::from_str(&field.text)] };
    }

    // What leaves while its form stays was not sent. UIKit asks this of the views that it saves from.
    fn set_offers_to_save(&self, offers: bool) {
        // SAFETY: `UIView` has this setter.
        let _: () = unsafe { msg_send![&*self.field, setUserInteractionEnabled: offers] };
    }

    fn leave_window(&self) {
        // SAFETY: `UIView` has this method, which takes nothing.
        let _: () = unsafe { msg_send![&*self.field, removeFromSuperview] };
    }
}
