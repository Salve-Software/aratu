//! Unseen native fields that UIKit types and edits in, and that the app's own field mirrors.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{
    ClassType, MainThreadMarker, MainThreadOnly, class, define_class, extern_class, msg_send, sel,
};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::NSString;

use super::surface::{EdgeInsets, Surface};
use super::{FieldKind, Responder, VIEW, View, menu};
use crate::host::{FieldText, tell};

/// The HID usages of the keys that end an edit.
const RETURN: isize = 0x28;
const ESCAPE: isize = 0x29;
/// `UIKeyModifierCommand`.
const COMMAND: isize = 1 << 20;
/// `UIControlEventEditingChanged`.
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
    #[unsafe(super(View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UIScrollView"]
    struct ScrollView;
);

extern_class!(
    #[unsafe(super(ScrollView, View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UITextView"]
    struct TextView;
);

/// A native field that touches pass through and VoiceOver skips, whose keys may end the edit.
macro_rules! unseen_field {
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

                #[unsafe(method(pressesBegan:withEvent:))]
                fn presses_began(&self, presses: &AnyObject, event: Option<&AnyObject>) {
                    if let Some(submitted) = ending(presses) {
                        return tell(move |host| host.finished(submitted));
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

unseen_field!(
    LineField,
    "AratuEditor",
    TextField,
    Control,
    View,
    Responder,
    NSObject
);
unseen_field!(
    PageField,
    "AratuPage",
    TextView,
    ScrollView,
    View,
    Responder,
    NSObject
);

/// Whether keys end an edit: `true` for one that submits it, `false` for one that leaves it.
fn ending(presses: &AnyObject) -> Option<bool> {
    // SAFETY: `presses` is the `NSSet` of `UIPress` UIKit passes on; `anyObject` returns one of
    // them or nil, a press has a `key` that may be nil, and a `UIKey` has both numbers.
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

/// A native field, what it was last told or passed on, the kind of field it is and its menu.
struct Editor {
    field: Retained<AnyObject>,
    menu: OnceCell<Option<Retained<AnyObject>>>,
    text: RefCell<FieldText>,
    kind: Cell<Option<FieldKind>>,
}

thread_local! {
    static LINE: RefCell<Option<Rc<Editor>>> = const { RefCell::new(None) };
    static PAGE: RefCell<Option<Rc<Editor>>> = const { RefCell::new(None) };
    static CURRENT: RefCell<Option<Rc<Editor>>> = const { RefCell::new(None) };
}

/// Edits a field in an unseen native one over it, with a keyboard if it writes; on the main thread.
pub fn edit(field: &FieldText, kind: FieldKind, frame: [f32; 4], size: f32) {
    let kept = if kind.pages() { &PAGE } else { &LINE };
    let editor = kept.with_borrow(Clone::clone).or_else(|| {
        let view = VIEW.with_borrow(Clone::clone)?;
        let editor = Rc::new(Editor::over(&view, kind.pages())?);
        kept.set(Some(Rc::clone(&editor)));
        Some(editor)
    });
    if let Some(editor) = editor {
        CURRENT.set(Some(Rc::clone(&editor)));
        editor.hold(field, kind, frame, size);
    }
}

/// Stops editing and puts the keyboard away; on the main thread.
pub fn stop_editing() {
    if let Some(editor) = CURRENT.take() {
        editor.release();
    }
}

/// The field being edited and the interaction that shows menus over it, telling `view`.
pub(super) fn menu(view: &Surface) -> Option<(Retained<AnyObject>, Retained<AnyObject>)> {
    let editor = CURRENT.with_borrow(Clone::clone)?;
    let field = editor.field.clone();
    let menu = editor.menu.get_or_init(|| menu::interaction(&field, view));
    Some((field, menu.clone()?))
}

/// Passes on what the editor holds, when it changed since it was last told or passed on.
pub(super) fn report() {
    let Some(editor) = CURRENT.with_borrow(Clone::clone) else {
        return;
    };
    // SAFETY: `UIResponder` has `isFirstResponder`, which takes nothing.
    let editing: bool = unsafe { msg_send![&*editor.field, isFirstResponder] };
    let now = editor.state();
    if !editing || *editor.text.borrow() == now {
        return;
    }
    editor.text.replace(now.clone());
    tell(move |host| host.edited(now));
}

impl Editor {
    /// An editor on top of `view`, which hears its changes: nothing of it is seen.
    fn over(view: &Surface, multiline: bool) -> Option<Self> {
        let class = match multiline {
            true => PageField::class(),
            false => LineField::class(),
        };
        let _main = MainThreadMarker::from(view);
        // SAFETY: this is the main thread, and each call is a UIKit method with this signature:
        // the initializer of a view, setters of both kinds of field or, where told apart, of the
        // one it is, `addSubview:`, and the target's `editingChanged`, which takes no argument.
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
                text: RefCell::default(),
                kind: Cell::new(None),
            })
        }
    }

    /// Puts what the app's field holds in the editor, over it, and takes the keyboard.
    fn hold(&self, field: &FieldText, kind: FieldKind, frame: [f32; 4], size: f32) {
        let [x, y, width, height] = frame.map(CGFloat::from);
        let frame = CGRect {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        };
        let now = self.state();
        self.become_kind(kind);
        let [from, to] = field.selection;
        let selection = [from.min(to), from.max(to)];
        self.text.replace(FieldText {
            composing: None,
            selection,
            ..field.clone()
        });
        let native = &*self.field;
        // SAFETY: setters and getters of both kinds of field, `UIFont`, `UIResponder` and the
        // `UITextInput` protocol the fields implement, with these signatures; a position from an
        // offset outside the text is nil and skipped.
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
            let _: bool = msg_send![native, becomeFirstResponder];
        }
    }

    /// Sets the keyboard and what goes with it, and shows it again if it was up for another kind.
    fn become_kind(&self, kind: FieldKind) {
        if self.kind.replace(Some(kind)) == Some(kind) {
            return;
        }
        let native = &*self.field;
        let (capitals, correction): (isize, isize) = if kind.corrects { (2, 0) } else { (0, 1) };
        // SAFETY: setters of `UITextInputTraits`, of `UITextView` on a text view only, and a
        // method of `UIResponder`, with these signatures. The numbers are
        // `UITextAutocapitalizationTypeSentences` and None, and `UITextAutocorrectionTypeDefault`
        // and No.
        unsafe {
            if kind.pages() {
                let _: () = msg_send![native, setEditable: !kind.read_only];
            }
            let _: () = msg_send![native, setKeyboardType: kind.keyboard];
            let _: () = msg_send![native, setAutocapitalizationType: capitals];
            let _: () = msg_send![native, setAutocorrectionType: correction];
            let _: () = msg_send![native, setSecureTextEntry: kind.secure];
            let _: () = msg_send![native, reloadInputViews];
        }
    }

    fn release(&self) {
        self.text.take();
        // SAFETY: `UIResponder` and both kinds of field have these with these signatures.
        unsafe {
            let _: bool = msg_send![&*self.field, resignFirstResponder];
            let _: () = msg_send![&*self.field, setText: Option::<&NSString>::None];
        }
    }

    /// Selects from one offset to a later one, in UTF-16 units: UIKit knows no other way.
    fn select(&self, [from, to]: [i32; 2]) {
        let native = &*self.field;
        // SAFETY: both kinds of field implement `UITextInput`, whose methods these are; each
        // position or range may be nil, and then nothing is selected.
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

    fn state(&self) -> FieldText {
        let native = &*self.field;
        // SAFETY: getters of both kinds of field and of `UITextInput`, which they implement: the
        // text and the ranges may be nil, a range has a start and an end, and offsets are in
        // UTF-16 units.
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
