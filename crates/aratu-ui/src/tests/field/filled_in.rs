use aratu_shell::{Autofill, Capitalize, Keyboard, TextInput};

use crate::headless::filling;
use crate::host::text_input;
use crate::{
    Element, Headless, Signal, Stack, column, overlay, scroll, show, signal, stack, text,
    text_input,
};

const NAME: &str = "ana@example.com";
const PASSWORD: &str = "low-tide-29";
const KNOWN: [(Autofill, &str); 2] = [(Autofill::Username, NAME), (Autofill::Password, PASSWORD)];

fn field(value: Signal<String>, name: &str) -> Element {
    text_input(value).placeholder(name).height(40.0)
}

fn open(root: impl FnOnce() -> Element) -> Headless {
    Headless::new(300.0, 600.0, 1.0, root)
}

fn asked() -> TextInput {
    text_input::text_input().expect("a field with the focus")
}

fn both() -> (String, String) {
    (NAME.into(), PASSWORD.into())
}

#[derive(Clone, Copy)]
struct Account {
    name: Signal<String>,
    password: Signal<String>,
    is_signed_in: Signal<bool>,
}

impl Account {
    fn new() -> Self {
        Self {
            name: signal(String::new()),
            password: signal(String::new()),
            is_signed_in: signal(false),
        }
    }

    fn form(self) -> Element {
        let sign_in = text("Sign in").on_tap(move || self.is_signed_in.set(true));
        column()
            .child(field(self.name, "Email").keyboard(Keyboard::Email))
            .child(field(self.password, "Password").secure())
            .child(sign_in)
    }

    fn app(self) -> Element {
        let is_open = move || !self.is_signed_in.get();
        let inside = show(move || self.is_signed_in.get(), || text("Welcome"));
        column()
            .fill()
            .child(show(is_open, move || self.form()))
            .child(inside)
    }
}

#[test]
fn the_phone_fills_in_the_name_and_the_password() {
    let account = Account::new();
    let mut app = open(move || account.app());
    app.tap("Password");
    app.autofill(&KNOWN);
    assert_eq!((account.name.get(), account.password.get()), both());
    assert!(app.is_keyboard_shown());
    app.type_text("0");
    assert_eq!(
        account.password.get(),
        "low-tide-290",
        "after what is there"
    );
}

#[test]
fn a_password_is_offered_to_save_as_its_page_leaves() {
    let account = Account::new();
    let mut app = open(move || account.app());
    app.tap("Email");
    app.type_text(NAME);
    app.tap("Password");
    app.type_text(PASSWORD);
    assert_eq!(app.offered_password(), None, "while it is written");
    app.tap("Sign in");
    assert_eq!(app.offered_password(), Some(both()));
}

#[test]
fn nothing_is_offered_of_a_form_without_a_password_in_it() {
    let account = Account::new();
    let mut app = open(move || account.app());
    app.tap("Email");
    app.type_text(NAME);
    app.tap("Sign in");
    assert_eq!(app.offered_password(), None);

    let account = Account::new();
    account.name.set(NAME.into());
    account.password.set(PASSWORD.into());
    let mut app = open(move || account.app());
    app.tap("Sign in");
    assert_eq!(app.offered_password(), None, "nobody wrote in it");
}

#[test]
fn a_page_that_is_covered_has_left_and_one_under_a_dialog_has_not() {
    let account = Account::new();
    let (screens, asks) = (Stack::new(0), signal(false));
    let mut app = open(move || {
        let dialog = move || overlay(asks, || text("Wrong password").accessibility_modal());
        let page = move |number| match number {
            0 => column().child(account.form()).child(dialog()),
            _ => text("Welcome"),
        };
        stack(screens, page)
    });
    app.tap("Email");
    app.type_text(NAME);
    app.tap("Password");
    app.type_text(PASSWORD);
    asks.set(true);
    app.settle();
    assert_eq!(app.offered_password(), None, "behind a dialog");
    asks.set(false);
    screens.push(1);
    app.advance(0.05);
    assert_eq!(app.offered_password(), None, "still in sight");
    app.settle();
    assert_eq!(app.offered_password(), Some(both()));
}

#[test]
fn a_form_that_waits_for_its_server_is_still_there() {
    let account = Account::new();
    let is_sending = signal(false);
    let mut app = open(move || account.form().disabled(is_sending));
    app.tap("Password");
    app.autofill(&KNOWN);
    is_sending.set(true);
    app.settle();
    assert_eq!(app.offered_password(), None);
    is_sending.set(false);
    app.settle();
    app.tap("Password");
    app.autofill(&[(Autofill::Password, "high-tide-30")]);
    assert_eq!(account.password.get(), "high-tide-30");
}

#[test]
fn a_name_that_was_asked_a_page_before_goes_with_the_password() {
    let account = Account::new();
    let screens = Stack::new(0);
    let mut app = open(move || {
        stack(screens, move |number| match number {
            0 => field(account.name, "Email").autofill(Autofill::Username),
            1 => field(account.password, "Password").secure(),
            _ => text("Welcome"),
        })
    });
    app.tap("Email");
    app.type_text(NAME);
    screens.push(1);
    app.settle();
    assert_eq!(app.offered_password(), None, "a name is no password");
    app.tap("Password");
    app.type_text(PASSWORD);
    screens.push(2);
    app.settle();
    assert_eq!(app.offered_password(), Some(both()));
}

#[test]
fn a_field_that_comes_or_goes_does_not_end_its_form() {
    let account = Account::new();
    let (again, is_new) = (signal(String::new()), signal(false));
    let mut app = open(move || {
        let repeat = move || field(again, "Again").secure();
        account.form().child(show(is_new, repeat))
    });
    app.tap("Password");
    app.autofill(&KNOWN);
    is_new.set(true);
    app.settle();
    app.tap("Password");
    app.autofill(&[(Autofill::NewPassword, "new-moon-31")]);
    assert_eq!(
        (account.password.get(), again.get()),
        ("new-moon-31".into(), "new-moon-31".into()),
        "a password that is asked twice is a new one"
    );
    is_new.set(false);
    app.settle();
    assert_eq!(app.offered_password(), None);
}

#[test]
fn a_form_that_takes_the_place_of_another_one_is_a_new_one() {
    let (first, second) = (Account::new(), Account::new());
    let is_second = signal(false);
    let mut app = open(move || {
        let of = move |account: Account| move || account.form();
        column()
            .child(show(move || !is_second.get(), of(first)))
            .child(show(is_second, of(second)))
    });
    app.tap("Password");
    app.autofill(&KNOWN);
    is_second.set(true);
    app.settle();
    assert_eq!(app.offered_password(), Some(both()));
    app.tap("Password");
    app.autofill(&[(Autofill::Password, PASSWORD)]);
    assert_eq!(first.password.get(), PASSWORD);
    assert_eq!(second.password.get(), PASSWORD);
}

#[test]
fn a_field_far_down_is_filled_in_too() {
    let account = Account::new();
    let mut app = open(move || {
        let far = column().height(900.0).shrink(0.0);
        let password = field(account.password, "Password").secure().shrink(0.0);
        let page = column()
            .child(field(account.name, "Email").shrink(0.0))
            .child(far)
            .child(password);
        scroll().fill().child(page)
    });
    app.tap("Email");
    app.autofill(&KNOWN);
    assert_eq!(account.password.get(), PASSWORD);
}

#[test]
fn the_phone_hears_where_the_field_is_after_a_scroll() {
    let account = Account::new();
    let position = signal(0.0);
    let mut app = open(move || {
        let form = account.form().shrink(0.0);
        let more = column().height(900.0).shrink(0.0);
        let page = scroll().fill().position(position);
        page.child(form).child(more)
    });
    app.tap("Password");
    let tops = || filling::frames().iter().map(|frame| frame[1]).collect();
    let before: Vec<f32> = tops();
    assert_eq!(before, [0.0, 40.0]);
    position.set(25.0);
    app.settle();
    let after: Vec<f32> = tops();
    assert_eq!(after, [0.0, 15.0], "of the one that is written in");
}

#[test]
fn a_name_is_not_corrected_and_a_code_has_digits() {
    let account = Account::new();
    let code = signal(String::new());
    let mut app = open(move || {
        column()
            .child(field(account.name, "User"))
            .child(field(account.password, "Password").secure())
            .child(field(code, "Code").autofill(Autofill::OneTimeCode))
    });
    app.tap("User");
    let name = asked();
    assert_eq!(name.autofill, Autofill::Username);
    assert_eq!(
        (name.capitalize, name.autocorrect),
        (Capitalize::Never, false)
    );
    app.tap("Code");
    assert_eq!(asked().keyboard, Keyboard::Number);
    app.autofill(&[(Autofill::OneTimeCode, "314159")]);
    assert_eq!(code.get(), "314159");
}

#[test]
fn a_field_for_a_password_hides_it() {
    let password = signal(PASSWORD.to_owned());
    let app = open(move || field(password, "Password").autofill(Autofill::NewPassword));
    assert!(app.find(PASSWORD).is_none());
    let shown = app.find("Password").expect("the field").value;
    assert_eq!(shown, "\u{2022}".repeat(PASSWORD.len()));
}

#[test]
#[should_panic(
    expected = "no field here is for a OneTimeCode. Those of the screen are for [Username, Password]"
)]
fn what_no_field_takes_is_told() {
    let account = Account::new();
    let mut app = open(move || account.form());
    app.tap("Password");
    app.autofill(&[(Autofill::OneTimeCode, "314159")]);
}
