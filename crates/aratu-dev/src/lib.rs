//! The messages between the command line tool and an app in development, over a socket.

use std::io::{self, Error, ErrorKind, Read, Write};

/// The environment variable with the address of the tool, for the app to connect to.
pub const ADDRESS_VARIABLE: &str = "ARATU_DEV";

/// The environment variable with the file of a session, for the app to play it instead of opening.
pub const REPLAY_VARIABLE: &str = "ARATU_REPLAY";

/// The one with the folder for the pictures of a session.
pub const PICTURES_VARIABLE: &str = "ARATU_REPLAY_PICTURES";

/// The one with the only moment of a session to show, in seconds.
pub const MOMENT_VARIABLE: &str = "ARATU_REPLAY_AT";

const MAX_LENGTH: u32 = 1 << 30;

/// A message from the tool to the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToApp {
    /// The dynamic library of its new version.
    Library(Vec<u8>),
    /// What the compiler says of a new version that does not build.
    BuildErrors(String),
    /// Turns the inspector of elements on or off.
    ToggleInspector,
}

/// A panic in the code of the framework, which whoever runs the app can report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crash {
    /// What it said.
    pub said: String,
    /// The line of the sources, as `aratu-ui/src/list.rs:12`.
    pub place: String,
    /// The calls that led to it, the last one first. Only those of the framework have a name.
    pub calls: String,
}

/// A message from the app to the tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FromApp {
    Reloaded,
    Failed(String),
    /// The element chosen in the inspector, and where the code makes it.
    Selected(String),
    /// The next part of the file of the session. One that begins with `{` begins another file.
    Session(Vec<u8>),
    /// The color behind the app on a phone in light colors, and on a dark one.
    Backgrounds([[u8; 3]; 2]),
    /// The framework itself broke, and not the app.
    Broke(Crash),
}

impl ToApp {
    pub fn write_to(&self, stream: &mut impl Write) -> io::Result<()> {
        match self {
            Self::Library(bytes) => write_frame(stream, 0, bytes),
            Self::BuildErrors(errors) => write_frame(stream, 1, errors.as_bytes()),
            Self::ToggleInspector => write_frame(stream, 2, &[]),
        }
    }

    /// Waits for a message.
    pub fn read_from(stream: &mut impl Read) -> io::Result<Self> {
        match read_frame(stream)? {
            (0, bytes) => Ok(Self::Library(bytes)),
            (1, errors) => Ok(Self::BuildErrors(text_of(&errors))),
            (2, _) => Ok(Self::ToggleInspector),
            (kind, _) => Err(unknown(kind)),
        }
    }
}

impl FromApp {
    pub fn write_to(&self, stream: &mut impl Write) -> io::Result<()> {
        match self {
            Self::Reloaded => write_frame(stream, 0, &[]),
            Self::Failed(reason) => write_frame(stream, 1, reason.as_bytes()),
            Self::Selected(element) => write_frame(stream, 2, element.as_bytes()),
            Self::Session(told) => write_frame(stream, 3, told),
            Self::Backgrounds(colors) => write_frame(stream, 4, colors.as_flattened()),
            Self::Broke(Crash { said, place, calls }) => {
                let texts = [place, calls, said].map(String::as_str);
                write_frame(stream, 5, texts.join("\0").as_bytes())
            }
        }
    }

    /// Waits for a message.
    pub fn read_from(stream: &mut impl Read) -> io::Result<Self> {
        match read_frame(stream)? {
            (0, _) => Ok(Self::Reloaded),
            (1, reason) => Ok(Self::Failed(text_of(&reason))),
            (2, element) => Ok(Self::Selected(text_of(&element))),
            (3, told) => Ok(Self::Session(told)),
            (4, colors) => match *colors.as_chunks().0 {
                [light, dark] => Ok(Self::Backgrounds([light, dark])),
                _ => Err(unknown(4)),
            },
            (5, texts) => {
                let texts = text_of(&texts);
                let mut texts = texts.splitn(3, '\0').map(str::to_owned);
                let mut next = || texts.next().unwrap_or_default();
                let (place, calls, said) = (next(), next(), next());
                Ok(Self::Broke(Crash { said, place, calls }))
            }
            (kind, _) => Err(unknown(kind)),
        }
    }
}

fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn unknown(kind: u8) -> Error {
    let message = format!("unknown message {kind}: the tool and the app have different versions");
    Error::new(ErrorKind::InvalidData, message)
}

fn write_frame(stream: &mut impl Write, kind: u8, payload: &[u8]) -> io::Result<()> {
    let length = u32::try_from(payload.len()).map_err(Error::other)?;
    stream.write_all(&[kind])?;
    stream.write_all(&length.to_le_bytes())?;
    stream.write_all(payload)?;
    stream.flush()
}

fn read_frame(stream: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
    let mut header = [0; 5];
    stream.read_exact(&mut header)?;
    let [kind, length @ ..] = header;
    let length = u32::from_le_bytes(length);
    if length > MAX_LENGTH {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "the message is too long",
        ));
    }
    let mut payload = vec![0; length as usize];
    stream.read_exact(&mut payload)?;
    Ok((kind, payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_read_as_they_were_written() {
        let to_app = [
            ToApp::Library(vec![7; 70_000]),
            ToApp::BuildErrors("falta um `;`".into()),
            ToApp::ToggleInspector,
        ];
        let from_app = [
            FromApp::Reloaded,
            FromApp::Failed("não abriu".into()),
            FromApp::Selected("src/lib.rs:8".into()),
            FromApp::Session(b"{}\n\x01".to_vec()),
            FromApp::Backgrounds([[1, 2, 3], [4, 5, 6]]),
            FromApp::Broke(Crash {
                said: "a text with a \0 in it".into(),
                place: "aratu-ui/src/list.rs:12".into(),
                calls: "aratu_ui::list::measure\n…".into(),
            }),
        ];
        let mut stream = Vec::new();
        for message in &to_app {
            message.write_to(&mut stream).expect("a vector to write to");
        }
        for message in &from_app {
            message.write_to(&mut stream).expect("a vector to write to");
        }

        let mut stream = stream.as_slice();
        for message in to_app {
            assert_eq!(ToApp::read_from(&mut stream).ok(), Some(message));
        }
        for message in from_app {
            assert_eq!(FromApp::read_from(&mut stream).ok(), Some(message));
        }
        let end = FromApp::read_from(&mut stream).expect_err("nothing else");
        assert_eq!(end.kind(), ErrorKind::UnexpectedEof);
    }

    #[test]
    fn a_damaged_message_is_an_error_or_another_message() {
        let mut message = Vec::new();
        let library = ToApp::Library(vec![7; 100]);
        library
            .write_to(&mut message)
            .expect("a vector to write to");
        aratu_damage::read_damaged(&message, |mut copy| {
            if let Ok(ToApp::Library(bytes)) = ToApp::read_from(&mut copy) {
                assert!(bytes.len() < 200);
            }
        });
    }

    #[test]
    fn a_message_of_another_version_is_an_error() {
        for bytes in [&[9, 0, 0, 0, 0][..], &[0, 255, 255, 255, 255]] {
            let error = ToApp::read_from(&mut &*bytes).expect_err("not a message");
            assert_eq!(error.kind(), ErrorKind::InvalidData);
        }
    }
}
