//! What a field does itself whose text has styles. UIKit knows only its letters, so its commands go to
//! the app as the keys that ask for the same.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, extern_class, msg_send, sel,
};

use super::super::{StyledField, app_of};
use super::CURRENT;
use crate::host::turns::AppId;
use crate::host::{KeyPress, notify_host};

const TAB: isize = 0x2b;
const LETTER_X: isize = 0x1b;
const SHIFT: isize = 1 << 17;
const COMMAND: isize = 1 << 20;

// The codes that a `KeyPress` has, which are those of a Mac.
const TAB_OF_A_MAC: u16 = 48;
const BACKSPACE_OF_A_MAC: u16 = 51;
const NO_CODE: u16 = u16::MAX;

fn styled() -> Option<StyledField> {
    CURRENT.with_borrow(|editor| editor.as_ref()?.styled.get())
}

fn styled_of(field: &AnyObject) -> Option<StyledField> {
    let _turn = app_of(field).begin_turn()?;
    styled().filter(|_| super::is_current(field))
}

fn tell(app: AppId, press: KeyPress) {
    if let Some(_turn) = app.begin_turn() {
        notify_host(move |host| host.key_pressed(press));
    }
}

fn with_command(letter: char, shift: bool) -> KeyPress {
    KeyPress {
        code: NO_CODE,
        text: letter.into(),
        unmodified: letter.into(),
        shift,
        command: true,
        ..KeyPress::default()
    }
}

pub(super) fn is_styled(field: &AnyObject) -> bool {
    styled_of(field).is_some()
}

pub(super) fn command(field: &AnyObject, letter: char) -> bool {
    let is_styled = is_styled(field);
    if is_styled {
        tell(app_of(field), with_command(letter, false));
    }
    is_styled
}

pub(super) fn delete_at_start(field: &AnyObject) -> bool {
    let is_at_start = CURRENT.with_borrow(|editor| {
        let editor = editor.as_ref();
        editor.is_some_and(|editor| editor.content().selection == [0, 0])
    });
    let is_own = is_at_start && is_styled(field);
    if is_own {
        let press = KeyPress {
            code: BACKSPACE_OF_A_MAC,
            ..KeyPress::default()
        };
        tell(app_of(field), press);
    }
    is_own
}

pub(super) fn press(field: &AnyObject, usage: isize, held: isize) -> bool {
    let has_shift = held & SHIFT != 0;
    let press = match usage {
        TAB => KeyPress {
            code: TAB_OF_A_MAC,
            shift: has_shift,
            ..KeyPress::default()
        },
        LETTER_X if has_shift && held & COMMAND != 0 => with_command('x', true),
        _ => return false,
    };
    let is_styled = is_styled(field);
    if is_styled {
        tell(app_of(field), press);
    }
    is_styled
}

pub(super) fn can_perform(field: &AnyObject, action: Sel) -> Option<bool> {
    let styles = [
        sel!(toggleBoldface:),
        sel!(toggleItalics:),
        sel!(toggleUnderline:),
    ];
    styles.contains(&action).then(|| is_styled(field))
}

extern_class!(
    #[unsafe(super(NSObject))]
    #[name = "NSUndoManager"]
    pub(super) struct UndoManager;
);

define_class!(
    // SAFETY: the manager may be subclassed, and this one has no `Drop`.
    #[unsafe(super(UndoManager, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuSteps"]
    #[ivars = AppId]
    pub(super) struct Steps;

    impl Steps {
        #[unsafe(method(canUndo))]
        fn can_undo(&self) -> bool {
            self.styled().is_some_and(|field| field.can_undo)
        }

        #[unsafe(method(canRedo))]
        fn can_redo(&self) -> bool {
            self.styled().is_some_and(|field| field.can_redo)
        }

        #[unsafe(method(undo))]
        fn undo(&self) {
            tell(*self.ivars(), with_command('z', false));
        }

        #[unsafe(method(redo))]
        fn redo(&self) {
            tell(*self.ivars(), with_command('z', true));
        }
    }
);

impl Steps {
    pub(super) fn manager(main: MainThreadMarker) -> Retained<AnyObject> {
        let this = Self::alloc(main).set_ivars(AppId::current());
        // SAFETY: `init` is the initializer of the class, and what UIKit registers is not needed.
        let this: Retained<Self> = unsafe {
            let this: Retained<Self> = msg_send![super(this), init];
            let _: () = msg_send![&*this, disableUndoRegistration];
            this
        };
        let manager = this.into_super();
        manager.into_super().into_super()
    }

    fn styled(&self) -> Option<StyledField> {
        let _turn = self.ivars().begin_turn()?;
        styled()
    }
}
