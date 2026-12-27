//! Hidden UIKit fields that receive the text the app's own field shows.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{
    ClassType, MainThreadMarker, MainThreadOnly, class, define_class, extern_class, msg_send, sel,
};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSString};

use super::view::{AratuView, EdgeInsets};
use super::{
    FieldTraits, Responder, ScrollView, VIEW, View, app_of, controller_of, hidden_keyboard, menu,
};
#[cfg(hosted)]
use crate::host::turns::Kept;
use crate::host::{FieldAccess, FieldText, notify_host};

const RETURN: isize = 0x28;
const ESCAPE: isize = 0x29;
const COMMAND: isize = 1 << 20;
const EDITING_CHANGED: usize = 1 << 17;

extern_class!(
    #[unsafe(super(View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UIControl"]
    struct Control;
);

extern_class!(
    #[unsafe(super(Control, View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UITextField"]
    struct TextField;
);

extern_class!(
    #[unsafe(super(ScrollView, View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UITextView"]
    struct TextView;
);

macro_rules! hidden_field {
    ($name:ident, $objc:tt, $($super:ident),+) => {
        define_class!(
            // SAFETY: the native field may be subclassed, and this one has no `Drop`.
            #[unsafe(super($($super),+))]
            #[thread_kind = MainThreadOnly]
            #[name = $objc]
            struct $name;

            impl $name {
                #[unsafe(method(pointInside:withEvent:))]
                fn point_inside(&self, _point: CGPoint, _event: Option<&AnyObject>) -> bool {
                    false
                }

                #[unsafe(method(isAccessibilityElement))]
                fn is_accessibility_element(&self) -> bool {
                    false
                }

                #[unsafe(method(canBecomeFirstResponder))]
                fn can_become_first_responder(&self) -> bool {
                    let turn = app_of(self).begin_turn();
                    turn.is_some_and(|_turn| is_current(self))
                }

                // UIKit shows a handle of its own at the start of these, even of a field that is clear.
                #[unsafe(method_id(selectionRectsForRange:))]
                fn selection_rects(&self, _range: &AnyObject) -> Retained<NSArray<AnyObject>> {
                    NSArray::new()
                }

                #[unsafe(method_id(inputView))]
                fn input_view(&self) -> Option<Retained<AnyObject>> {
                    let turn = app_of(self).begin_turn();
                    turn.and_then(|_turn| hidden_keyboard::view_instead())
                }

                #[unsafe(method(pressesBegan:withEvent:))]
                fn presses_began(&self, presses: &AnyObject, event: Option<&AnyObject>) {
                    if let Some(submitted) = editing_end(presses)
                        && let Some(_turn) = app_of(self).begin_turn()
                    {
                        return notify_host(move |host| host.editing_finished(submitted));
                    }
                    // SAFETY: `UIResponder` implements this method with this signature.
                    unsafe {
                        let _: () = msg_send![super(self), pressesBegan: presses, withEvent: event];
                    }
                }
            }
        );
    };
}

hidden_field!(
    HiddenTextField,
    "AratuEditor",
    TextField,
    Control,
    View,
    Responder,
    NSObject
);
hidden_field!(
    HiddenTextView,
    "AratuPage",
    TextView,
    ScrollView,
    View,
    Responder,
    NSObject
);

fn editing_end(presses: &AnyObject) -> Option<bool> {
    // SAFETY: `presses` is an `NSSet` of `UIPress`, whose `key` is a `UIKey` or nil.
    let (usage, held) = unsafe {
        let press: Option<Retained<AnyObject>> = msg_send![presses, anyObject];
        let key: Option<Retained<AnyObject>> = msg_send![&*press?, key];
        let key = key?;
        let usage: isize = msg_send![&*key, keyCode];
        let held: isize = msg_send![&*key, modifierFlags];
        (usage, held)
    };
    match usage {
        ESCAPE => Some(false),
        RETURN if held & COMMAND != 0 => Some(true),
        _ => None,
    }
}

struct Editor {
    field: Retained<AnyObject>,
    menu: OnceCell<Option<Retained<AnyObject>>>,
    reported: RefCell<FieldText>,
    traits: Cell<Option<FieldTraits>>,
}

thread_local! {
    static TEXT_FIELD: RefCell<Option<Rc<Editor>>> = const { RefCell::new(None) };
    static TEXT_VIEW: RefCell<Option<Rc<Editor>>> = const { RefCell::new(None) };
    static CURRENT: RefCell<Option<Rc<Editor>>> = const { RefCell::new(None) };
}

#[cfg(hosted)]
pub(super) fn keep_per_app(kept: &mut Kept) {
    for editor in [&TEXT_FIELD, &TEXT_VIEW, &CURRENT] {
        kept.ref_cell(editor, None);
    }
}

/// Edits a field with a hidden UIKit one placed over it. Must run on the main thread.
pub fn edit(field: &FieldText, kind: FieldTraits, frame: [f32; 4], size: f32) {
    let kept = if kind.uses_text_view() {
        &TEXT_VIEW
    } else {
        &TEXT_FIELD
    };
    let editor = kept.with_borrow(Clone::clone).or_else(|| {
        let view = VIEW.with_borrow(Clone::clone)?;
        let editor = Rc::new(Editor::new(&view, kind.uses_text_view())?);
        kept.set(Some(Rc::clone(&editor)));
        Some(editor)
    });
    if let Some(editor) = editor {
        CURRENT.set(Some(Rc::clone(&editor)));
        editor.show(field, kind, frame, size);
    }
}

/// Ends editing and hides the keyboard. Must run on the main thread.
pub fn stop_editing() {
    if let Some(editor) = CURRENT.take() {
        editor.stop();
    }
    hidden_keyboard::end();
}

pub(super) fn is_editing() -> bool {
    CURRENT.with_borrow(Option::is_some)
}

pub(super) fn let_go_of_focus() {
    if let Some(editor) = CURRENT.with_borrow(Clone::clone) {
        // SAFETY: `UIResponder` has `resignFirstResponder`, which takes nothing.
        let _: bool = unsafe { msg_send![&*editor.field, resignFirstResponder] };
    }
}

pub(super) fn take_focus() {
    if let Some(editor) = CURRENT.with_borrow(Clone::clone) {
        editor.take_focus();
        editor.reload_keyboard();
    }
}

pub(super) fn field_and_menu(
    view: &AratuView,
) -> Option<(Retained<AnyObject>, Retained<AnyObject>)> {
    let editor = CURRENT.with_borrow(Clone::clone)?;
    let field = editor.field.clone();
    let menu = editor
        .menu
        .get_or_init(|| menu::add_interaction(&field, view));
    Some((field, menu.clone()?))
}

// The traits that tell a reader of a field have no public names, so UIKit's own fields are asked.
// Before there is a reader they answer nothing.
pub(super) fn access_traits(of: FieldAccess) -> u64 {
    let edited = CURRENT.with_borrow(|editor| {
        let editor = editor.as_ref().filter(|_| of.is_edited);
        editor.map(|editor| editor.field.clone())
    });
    let field = edited.unwrap_or_else(|| field_like(of));
    // SAFETY: every object answers this in UIKit, with a 64-bit integer.
    unsafe { msg_send![&*field, accessibilityTraits] }
}

fn field_like(of: FieldAccess) -> Retained<AnyObject> {
    thread_local! {
        static FIELDS: [OnceCell<Retained<AnyObject>>; 3] = const { [const { OnceCell::new() }; 3] };
    }
    let kind = if of.is_multiline {
        2
    } else {
        usize::from(of.is_secure)
    };
    FIELDS.with(|fields| {
        let field = fields[kind].get_or_init(|| {
            let class = if of.is_multiline {
                TextView::class()
            } else {
                TextField::class()
            };
            // SAFETY: both are views with this setter, made with `new` on the main thread.
            unsafe {
                let field: Retained<AnyObject> = msg_send![class, new];
                let _: () = msg_send![&*field, setSecureTextEntry: of.is_secure];
                field
            }
        });
        field.clone()
    })
}

fn is_current(field: &AnyObject) -> bool {
    CURRENT.with_borrow(|editor| {
        let current = editor.as_ref();
        current.is_some_and(|editor| std::ptr::eq(&raw const *editor.field, field))
    })
}

// What is shown over the app, as an alert, gives the keyboard back when it closes.
pub(super) fn focus_left(view: &AratuView, field: &AnyObject) {
    let shown_over = controller_of(view).and_then(|controller| {
        // SAFETY: a view controller has this getter, which may return nil.
        let over: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*controller, presentedViewController] };
        over
    });
    if is_current(field) && shown_over.is_none() && !hidden_keyboard::is_quiet() {
        notify_host(|host| host.focus_lost());
    }
}

pub(super) fn report_changes() {
    let Some(editor) = CURRENT.with_borrow(Clone::clone) else {
        return;
    };
    let now = editor.content();
    if !editor.has_focus() || hidden_keyboard::is_quiet() || *editor.reported.borrow() == now {
        return;
    }
    editor.reported.replace(now.clone());
    notify_host(move |host| host.field_edited(now));
}

impl Editor {
    fn new(view: &AratuView, multiline: bool) -> Option<Self> {
        let class = if multiline {
            HiddenTextView::class()
        } else {
            HiddenTextField::class()
        };
        let _main = MainThreadMarker::from(view);
        // SAFETY: UIKit methods with these signatures, called on the main thread.
        unsafe {
            let field: Option<Retained<AnyObject>> = msg_send![class, new];
            let field = field?;
            let _: () = msg_send![&*field, setAlpha: 0.0 as CGFloat];
            let _: () = msg_send![&*field, setDelegate: view];
            if multiline {
                let none = EdgeInsets::default();
                let _: () = msg_send![&*field, setScrollEnabled: false];
                let _: () = msg_send![&*field, setTextContainerInset: none];
                let container: Retained<AnyObject> = msg_send![&*field, textContainer];
                let _: () = msg_send![&*container, setLineFragmentPadding: 0.0 as CGFloat];
            } else {
                let _: () = msg_send![
                    &*field,
                    addTarget: view,
                    action: sel!(editingChanged),
                    forControlEvents: EDITING_CHANGED
                ];
            }
            let _: () = msg_send![view, addSubview: &*field];
            Some(Self {
                field,
                menu: OnceCell::new(),
                reported: RefCell::default(),
                traits: Cell::new(None),
            })
        }
    }

    fn show(&self, field: &FieldText, kind: FieldTraits, frame: [f32; 4], size: f32) {
        let [x, y, width, height] = frame.map(CGFloat::from);
        let frame = CGRect {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        };
        let now = self.content();
        self.set_traits(kind);
        let [from, to] = field.selection;
        let selection = [from.min(to), from.max(to)];
        self.reported.replace(FieldText {
            composing: None,
            selection,
            ..field.clone()
        });
        let native = &*self.field;
        // SAFETY: UIKit methods with these signatures, called on the main thread.
        unsafe {
            let _: () = msg_send![native, setFrame: frame];
            let font: Retained<AnyObject> =
                msg_send![class!(UIFont), systemFontOfSize: CGFloat::from(size)];
            let _: () = msg_send![native, setFont: &*font];
            if now.text != field.text {
                let _: () = msg_send![native, setText: &*NSString::from_str(&field.text)];
            }
            if now.text != field.text || now.selection != selection {
                self.select(selection);
            }
        }
        if !self.has_focus() && !hidden_keyboard::is_leaving() {
            self.take_focus();
        }
    }

    fn has_focus(&self) -> bool {
        // SAFETY: `UIResponder` has `isFirstResponder`, which takes nothing.
        unsafe { msg_send![&*self.field, isFirstResponder] }
    }

    // UIKit puts the caret at the end of a field that gets the focus, and tells of it.
    fn take_focus(&self) {
        let selection = self.reported.borrow().selection;
        hidden_keyboard::quietly(|| {
            // SAFETY: `UIResponder` has `becomeFirstResponder`, which takes nothing.
            let _: bool = unsafe { msg_send![&*self.field, becomeFirstResponder] };
            self.select(selection);
        });
    }

    fn reload_keyboard(&self) {
        // SAFETY: `UIResponder` has `reloadInputViews`, which takes nothing.
        let _: () = unsafe { msg_send![&*self.field, reloadInputViews] };
    }

    fn set_traits(&self, kind: FieldTraits) {
        if self.traits.replace(Some(kind)) == Some(kind) {
            return;
        }
        let native = &*self.field;
        let correction = isize::from(!kind.corrects);
        // SAFETY: UIKit setters with these signatures; the first two are only called on a
        // `UITextView`.
        unsafe {
            if kind.uses_text_view() {
                let _: () = msg_send![native, setEditable: !kind.read_only];
                let _: () = msg_send![native, setScrollsToTop: false];
            }
            let _: () = msg_send![native, setKeyboardType: kind.keyboard];
            let _: () = msg_send![native, setAutocapitalizationType: kind.capitals];
            let _: () = msg_send![native, setReturnKeyType: kind.return_key];
            let _: () = msg_send![native, setAutocorrectionType: correction];
            let _: () = msg_send![native, setSecureTextEntry: kind.secure];
            let _: () = msg_send![native, reloadInputViews];
        }
    }

    fn stop(&self) {
        self.reported.take();
        // SAFETY: `UIResponder` and both kinds of field have these with these signatures.
        unsafe {
            let _: bool = msg_send![&*self.field, resignFirstResponder];
            let _: () = msg_send![&*self.field, setText: Option::<&NSString>::None];
        }
    }

    fn select(&self, [from, to]: [i32; 2]) {
        let native = &*self.field;
        // SAFETY: both classes implement `UITextInput`, whose methods these are.
        unsafe {
            let start: Retained<AnyObject> = msg_send![native, beginningOfDocument];
            let position = |offset: i32| -> Option<Retained<AnyObject>> {
                msg_send![native, positionFromPosition: &*start, offset: offset as isize]
            };
            let (Some(from), Some(to)) = (position(from), position(to)) else {
                return;
            };
            let range: Option<Retained<AnyObject>> =
                msg_send![native, textRangeFromPosition: &*from, toPosition: &*to];
            if let Some(range) = range {
                let _: () = msg_send![native, setSelectedTextRange: &*range];
            }
        }
    }

    fn content(&self) -> FieldText {
        let native = &*self.field;
        // SAFETY: both classes implement `UITextInput`, whose methods these are.
        unsafe {
            let text: Option<Retained<NSString>> = msg_send![native, text];
            let text = text.map(|text| text.to_string()).unwrap_or_default();
            let start: Retained<AnyObject> = msg_send![native, beginningOfDocument];
            let ends = |range: Option<Retained<AnyObject>>| {
                range.map(|range| {
                    let from: Retained<AnyObject> = msg_send![&*range, start];
                    let to: Retained<AnyObject> = msg_send![&*range, end];
                    [&from, &to].map(|position| {
                        let offset: isize =
                            msg_send![native, offsetFromPosition: &*start, toPosition: &**position];
                        offset as i32
                    })
                })
            };
            let end = text.encode_utf16().count() as i32;
            FieldText {
                selection: ends(msg_send![native, selectedTextRange]).unwrap_or([end, end]),
                composing: ends(msg_send![native, markedTextRange]),
                text,
            }
        }
    }
}
