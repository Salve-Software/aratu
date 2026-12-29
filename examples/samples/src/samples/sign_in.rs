//! Signing in, or up. The phone fills in the password and the code from a message, and offers to save what
//! was typed as its page leaves.

use std::collections::BTreeMap;

use aratu::net::{Request, Result};
use aratu::prelude::*;
use serde::{Deserialize, Serialize};

const ACCOUNT: &str = "https://harbor.example/account";

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Step {
    SignIn,
    SignUp,
    Code,
    Inside,
}

#[derive(Clone, Copy)]
struct Account {
    steps: Stack<Step>,
    email: Signal<String>,
    is_sending: Signal<bool>,
    error: Signal<Option<String>>,
}

async fn post(words: BTreeMap<&str, String>) -> Result<()> {
    fetch(Request::post(ACCOUNT, "").json(&words)?)
        .await?
        .ok()?;
    Ok(())
}

pub(crate) fn sample() -> Element {
    let account = Account {
        steps: Stack::saved("steps", Step::SignIn),
        email: saved("email", String::new()),
        is_sending: signal(false),
        error: signal(None),
    };
    stack(account.steps, move |step| match step {
        Step::SignIn => account.sign_in(),
        Step::SignUp => account.sign_up(),
        Step::Code => account.code(),
        Step::Inside => page("Harbor").child(body("The tide turns at six.")).into(),
    })
}

impl Account {
    fn sign_in(self) -> Element {
        let password = signal(String::new());
        let field = text_field(password).label("Password").secure();
        let sign_up = button("I am new here").kind(ButtonKind::Plain);
        page("Welcome")
            .child(self.email_field())
            .child(field.error(self.error))
            .child(sign_up.on_tap(move || self.steps.push(Step::SignUp)))
            .footer(self.button("Sign in", ("password", password), Step::Code))
            .into()
    }

    fn sign_up(self) -> Element {
        let password = signal(String::new());
        let field = text_field(password).label("New password");
        let field = field.autofill(Autofill::NewPassword);
        page("New here")
            .child(self.email_field())
            .child(field.error(self.error))
            .footer(self.button("Sign up", ("new", password), Step::Code))
            .into()
    }

    fn code(self) -> Element {
        let code = signal(String::new());
        let field = text_field(code).label("The code in the message");
        let field = field.autofill(Autofill::OneTimeCode);
        page("Is it you?")
            .child(field.error(self.error))
            .child(paste_button(move |text| code.set(text.trim().to_owned())))
            .footer(self.button("Go on", ("code", code), Step::Inside))
            .into()
    }

    fn email_field(self) -> TextField {
        let field = text_field(self.email).label("Email");
        field.keyboard(Keyboard::Email)
    }

    fn button(self, label: &str, asked: (&'static str, Signal<String>), next: Step) -> Button {
        let send = move || {
            let (name, value) = asked;
            let words = BTreeMap::from([("email", self.email.get()), (name, value.get())]);
            self.is_sending.set(true);
            spawn(async move {
                let answer = post(words).await;
                self.is_sending.set(false);
                self.error
                    .set(answer.as_ref().err().map(ToString::to_string));
                if answer.is_ok() {
                    self.steps.set([next]);
                }
            });
        };
        button(label).busy(self.is_sending).on_tap(send)
    }
}
