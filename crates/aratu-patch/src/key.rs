//! Who made a file: only what is signed with the key of an app gets into it.

use std::fmt;
use std::str::FromStr;

use ed25519_compact::{PublicKey, Signature};

use crate::Damaged;

const SIGNATURE: usize = Signature::BYTES;
const MOST_UNPACKED: usize = 256 << 20;

// A signature is for one kind of file, and says nothing for another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    Patch,
    List,
}

/// The half of the key of an app that is in it, and that finds out whether a file was signed with the other half.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key([u8; PublicKey::BYTES]);

/// The file is not signed with the key of the app, or it is damaged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotSigned;

impl fmt::Display for NotSigned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "this is not signed with the key of the app, or it is damaged"
        )
    }
}

impl std::error::Error for NotSigned {}

impl Purpose {
    pub(crate) fn message(self, content: &[u8]) -> Vec<u8> {
        let title: &[u8] = match self {
            Self::Patch => b"aratu patch\n",
            Self::List => b"aratu list\n",
        };
        [title, content].concat()
    }
}

impl Key {
    /// Unpacks a patch as it is at its address. What is returned can be kept, and `open` looks at it each time.
    pub fn unpack(&self, packed: &[u8]) -> Result<Vec<u8>, NotSigned> {
        let unpacked = miniz_oxide::inflate::decompress_to_vec_with_limit(packed, MOST_UNPACKED);
        let signed = unpacked.map_err(|_| NotSigned)?;
        self.open(&signed)?;
        Ok(signed)
    }

    /// Returns the bytes of a patch if it is signed.
    pub fn open<'a>(&self, signed: &'a [u8]) -> Result<&'a [u8], NotSigned> {
        let (signature, content) = signed.split_first_chunk().ok_or(NotSigned)?;
        self.check(Purpose::Patch, content, signature)?;
        Ok(content)
    }

    pub(crate) fn check(
        &self,
        purpose: Purpose,
        content: &[u8],
        signature: &[u8; SIGNATURE],
    ) -> Result<(), NotSigned> {
        let (key, signature) = (PublicKey::new(self.0), Signature::new(*signature));
        let checked = key.verify(purpose.message(content), &signature);
        checked.map_err(|_| NotSigned)
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&digits_of(&self.0))
    }
}

impl FromStr for Key {
    type Err = Damaged;

    fn from_str(digits: &str) -> Result<Self, Damaged> {
        bytes_of(digits)?.try_into().map(Self).map_err(|_| Damaged)
    }
}

#[doc(hidden)]
pub fn digits_of(bytes: &[u8]) -> String {
    let digit = |half: u8| char::from(b"0123456789abcdef"[usize::from(half)]);
    let digits = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    digits.map(digit).collect()
}

pub(crate) fn bytes_of(digits: &str) -> Result<Vec<u8>, Damaged> {
    let pairs = digits.as_bytes().chunks(2);
    let byte = |pair: &[u8]| {
        let pair = str::from_utf8(pair).ok().filter(|pair| pair.len() == 2)?;
        u8::from_str_radix(pair, 16).ok()
    };
    pairs.map(|pair| byte(pair).ok_or(Damaged)).collect()
}

#[cfg(any(test, feature = "make"))]
mod secret {
    use std::fmt;
    use std::str::FromStr;

    use ed25519_compact::{KeyPair, SecretKey, Seed};
    use miniz_oxide::deflate::compress_to_vec;

    use super::{Key, Purpose, bytes_of, digits_of};
    use crate::{Damaged, Patch};

    const BEST: u8 = 9;

    /// The half of the key of an app that signs. Whoever has it can change what the app does.
    #[derive(Clone)]
    pub struct SecretKeyOfApp(Seed);

    impl SecretKeyOfApp {
        /// Makes another key, by the random numbers of the system.
        pub fn generate() -> Self {
            Self(Seed::generate())
        }

        /// The half that belongs into the app.
        pub fn key(&self) -> Key {
            Key(*KeyPair::from_seed(self.0).pk)
        }

        /// Signs and packs a patch for its address.
        pub fn pack(&self, patch: &Patch) -> Vec<u8> {
            let content = patch.to_bytes();
            let mut signed = self.sign(Purpose::Patch, &content).to_vec();
            signed.extend(content);
            compress_to_vec(&signed, BEST)
        }

        pub(crate) fn sign(&self, purpose: Purpose, content: &[u8]) -> [u8; super::SIGNATURE] {
            let secret: SecretKey = KeyPair::from_seed(self.0).sk;
            *secret.sign(purpose.message(content), None)
        }
    }

    impl fmt::Display for SecretKeyOfApp {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(&digits_of(&*self.0))
        }
    }

    impl FromStr for SecretKeyOfApp {
        type Err = Damaged;

        fn from_str(digits: &str) -> Result<Self, Damaged> {
            let seed = bytes_of(digits)?.try_into().map_err(|_| Damaged)?;
            Ok(Self(Seed::new(seed)))
        }
    }
}

#[cfg(any(test, feature = "make"))]
pub use secret::SecretKeyOfApp;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Patch;

    fn patch() -> Patch {
        Patch {
            number: 7,
            build: vec![1, 2, 3],
            ..Patch::default()
        }
    }

    #[test]
    fn a_patch_opens_with_the_key_that_it_was_signed_for() {
        let secret = SecretKeyOfApp::generate();
        let packed = secret.pack(&patch());
        let kept = secret.key().unpack(&packed).expect("it is signed");
        let opened = secret.key().open(&kept).expect("it is still signed");
        assert_eq!(Patch::from_bytes(opened), Ok(patch()));
        let another = SecretKeyOfApp::generate().key();
        assert_eq!(another.unpack(&packed), Err(NotSigned));
    }

    #[test]
    fn one_other_bit_is_not_signed() {
        let secret = SecretKeyOfApp::generate();
        let kept = secret
            .key()
            .unpack(&secret.pack(&patch()))
            .expect("it is signed");
        for at in 0..kept.len() {
            let mut other = kept.clone();
            other[at] ^= 1 << (at % 8);
            assert_eq!(secret.key().open(&other), Err(NotSigned), "byte {at}");
        }
        assert_eq!(secret.key().open(&kept[..40]), Err(NotSigned));
    }

    #[test]
    fn keys_are_written_and_read_as_digits() {
        let secret = SecretKeyOfApp::generate();
        let same: SecretKeyOfApp = secret.to_string().parse().expect("a key");
        assert_eq!(same.key(), secret.key());
        assert_eq!(secret.key().to_string().parse(), Ok(secret.key()));
        assert_eq!("12".parse::<Key>(), Err(Damaged));
        assert_eq!("ü".repeat(32).parse::<Key>(), Err(Damaged));
    }
}
