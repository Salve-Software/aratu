//! What the tool tells an app of its updates, as it builds it.

use aratu_patch::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct About {
    pub(crate) app: &'static str,
    pub(crate) key: Key,
    pub(crate) address: &'static str,
}

impl About {
    pub(crate) fn of_this_app() -> Option<Self> {
        Self::from_words(option_env!("ARATU_UPDATES")?)
    }

    fn from_words(words: &'static str) -> Option<Self> {
        let mut words = words.split(' ');
        Some(Self {
            app: words.next()?,
            key: words.next()?.parse().ok()?,
            address: words.next()?,
        })
    }

    pub(crate) fn address_of(&self, file: &str) -> String {
        format!("{}/{file}", self.address.trim_end_matches('/'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_knows_its_key_and_its_address() {
        const KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
        const WORDS: &str = "com.example.tide 00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff \
                             https://example.com/updates/";
        let about = About::from_words(WORDS).expect("three words");
        assert_eq!(about.app, "com.example.tide");
        assert_eq!(about.key.to_string(), KEY);
        let file = about.address_of("ab.txt");
        assert_eq!(file, "https://example.com/updates/ab.txt");
        assert_eq!(
            About::from_words("com.example.tide 0011 https://example.com"),
            None
        );
    }
}
