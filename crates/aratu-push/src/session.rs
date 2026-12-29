//! What a session has of all this: the messages, and no address by which somebody reaches the phone.

use aratu_ui::{Written, text_without_secrets};

use crate::Token;
use crate::phone::Told;

pub(crate) const WRITTEN: Written<Told> = Written {
    write: |told| {
        let hidden = match told {
            Told::Token(Token { service, value }) => Told::Token(Token {
                service: *service,
                value: "x".repeat(value.len()),
            }),
            Told::Message(number, message) => Told::Message(*number, message.clone()),
        };
        let json = serde_json::to_string(&hidden).unwrap_or_default();
        text_without_secrets(&json).into_bytes()
    },
    read: |json| serde_json::from_slice(json).ok(),
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Message, Service};

    #[test]
    fn a_session_has_a_message_and_not_the_address_of_the_phone() {
        let service = Service::Firebase;
        let value = "cUxNq2".into();
        let token = (WRITTEN.write)(&Told::Token(Token { service, value }));
        let Some(Told::Token(token)) = (WRITTEN.read)(&token) else {
            panic!("a token");
        };
        assert_eq!((token.service, &*token.value), (service, "xxxxxx"));

        let mut message = Message::default();
        for (name, value) in [("chat", "7"), ("access_token", "7f3a")] {
            message.data.insert(name.into(), value.into());
        }
        let message = (WRITTEN.write)(&Told::Message(1, message));
        let Some(Told::Message(1, message)) = (WRITTEN.read)(&message) else {
            panic!("a message");
        };
        assert_eq!(
            (&*message.data["chat"], &*message.data["access_token"]),
            ("7", "xxxx")
        );
    }
}
