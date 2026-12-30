//! Those among the contacts of the user whom they choose for the app.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{Headless, ReplySender, ask_outside, step};
use serde::{Deserialize, Serialize};

use crate::platform;

/// Somebody that the user chose, as their contacts have them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contact {
    pub name: String,
    pub phones: Vec<String>,
    pub emails: Vec<String>,
}

type Picker = Rc<dyn Fn() -> Vec<Contact>>;

thread_local! {
    static PICKER: RefCell<Option<Picker>> = const { RefCell::new(None) };
}

/// Lets the user choose one of their contacts, as `pick_contacts` does.
pub async fn pick_contact() -> Option<Contact> {
    pick(false).await.into_iter().next()
}

/// Lets the user choose contacts, which are all that the app gets of them, and asks for no permission. Android before
/// version 17 gives one, with the phone number that is tapped.
pub async fn pick_contacts() -> Vec<Contact> {
    pick(true).await
}

async fn pick(are_several: bool) -> Vec<Contact> {
    let pick = |sender: ReplySender<Vec<Contact>>| {
        if Headless::is_running() {
            sender.send(picked_in_test(are_several));
        } else {
            platform::pick_contacts(are_several, sender);
        }
    };
    step(|| async { ask_outside("pick contacts", pick).await.unwrap_or_default() }).await
}

/// Chooses the contacts for the user of a headless app, for tests. Without it they choose nobody.
pub fn pick_contacts_with(pick: impl Fn() -> Vec<Contact> + 'static) {
    PICKER.set(Some(Rc::new(pick)));
}

fn picked_in_test(are_several: bool) -> Vec<Contact> {
    let picker = PICKER.with_borrow(Clone::clone);
    let mut picked = picker.map_or_else(Vec::new, |pick| pick());
    picked.truncate(if are_several { picked.len() } else { 1 });
    picked
}

#[cfg(test)]
mod tests {
    use aratu_ui::{column, signal, spawn};

    use super::*;

    fn dana() -> Contact {
        Contact {
            name: "Dana Reis".into(),
            phones: vec!["+55 48 99999-0001".into()],
            emails: vec!["dana@example.com".into()],
        }
    }

    #[test]
    fn an_app_gets_those_that_the_user_chooses() {
        let chosen = signal((None, Vec::new()));
        let choose = move || {
            let mut app = Headless::new(100.0, 100.0, 1.0, move || {
                spawn(async move { chosen.set((pick_contact().await, pick_contacts().await)) });
                column()
            });
            app.settle();
            chosen.get_untracked()
        };
        assert_eq!(choose(), (None, Vec::new()));
        pick_contacts_with(|| vec![dana(), Contact::default()]);
        assert_eq!(choose(), (Some(dana()), vec![dana(), Contact::default()]));
    }
}
