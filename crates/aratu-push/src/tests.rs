use aratu_notifications::{Permission, notified, request_permission};
use aratu_ui::{AppState, Config, Headless, effect, signal, spawn, text};

use super::*;

fn message(title: &str) -> Message {
    Message {
        id: "7".into(),
        title: title.into(),
        link: Some("app://chat/7".into()),
        ..Message::default()
    }
}

fn app_with(begin: impl FnOnce() + 'static) -> Headless {
    aratu_system::answer_requests_with(Permission::Granted);
    let mut app = Headless::launch(|| {
        aratu_ui::run(Config::default(), move || {
            begin();
            spawn(async {
                request_permission().await;
            });
            text("Chat")
        })
    });
    app.settle();
    app
}

fn titles() -> Vec<String> {
    notified().into_iter().map(|one| one.title).collect()
}

#[test]
fn a_server_hears_of_a_token_and_of_another_one() {
    let sent = signal(Vec::new());
    let mut app = Headless::new(100.0, 100.0, 1.0, move || {
        effect(move || {
            if let Some(token) = token() {
                sent.update(|sent| sent.push(token.value));
            }
        });
        text("Chat")
    });
    assert!(sent.get().is_empty());
    for value in ["one", "one", "two"] {
        set_token(Some(Token {
            service: Service::Apple,
            value: value.into(),
        }));
        app.settle();
    }
    assert_eq!(sent.get(), ["one", "two"]);
}

#[test]
fn a_message_is_shown_unless_somebody_in_the_app_minds() {
    let is_in_chat = signal(false);
    let heard = signal(0);
    let mut app = app_with(move || {
        on_message(move |_| {
            heard.set(heard.get() + 1);
            true
        });
        effect(move || {
            if is_in_chat.get() {
                on_message(|message| message.link.as_deref() != Some("app://chat/7"));
            }
        });
    });
    receive(message("On my way"));
    assert_eq!(titles(), ["On my way"]);
    assert_eq!(notified()[0].link.as_deref(), Some("app://chat/7"));
    aratu_notifications::cancel("7");
    assert!(titles().is_empty(), "by the name that its server gave it");

    is_in_chat.set(true);
    app.settle();
    receive(message("Where are you?"));
    assert!(titles().is_empty());
    assert_eq!(heard.get(), 2, "all hear of it");

    app.set_app_state(AppState::Hidden);
    receive(message("Hello?"));
    assert_eq!(titles(), ["Hello?"], "the phone asks nobody");
    assert_eq!(heard.get(), 2);
}

#[test]
fn one_without_a_title_is_only_for_the_app() {
    let heard = signal(String::new());
    let mut app = app_with(move || {
        on_message(move |message| {
            heard.set(message.data["chat"].clone());
            true
        });
    });
    let mut message = Message::default();
    message.data.insert("chat".into(), "7".into());
    app.set_app_state(AppState::Hidden);
    receive(message);
    assert_eq!(heard.get(), "7");
    assert!(notified().is_empty());
}
