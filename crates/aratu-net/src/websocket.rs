//! WebSockets: the interface a platform implements, and the protocol for one that has none.

mod client;
pub(crate) mod digest;
mod frames;
mod handshake;

use serde::Serialize;
use serde::de::DeserializeOwned;

pub use client::Client;
pub use frames::{close_frame, encode};
pub use handshake::Address;

use crate::{Error, Request, Result};

/// The longest message that is received; a longer one ends the connection.
pub const LARGEST_MESSAGE: usize = 64 << 20;

/// A message of a WebSocket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Text(String),
    Binary(Vec<u8>),
}

impl Message {
    /// Creates a text message with a value as JSON.
    pub fn json(value: &impl Serialize) -> Result<Self> {
        let text = serde_json::to_string(value);
        text.map(Self::Text)
            .map_err(|error| Error::Json(error.to_string()))
    }

    /// Reads the message as JSON.
    pub fn parse<T: DeserializeOwned>(&self) -> Result<T> {
        let value = match self {
            Self::Text(text) => serde_json::from_str(text),
            Self::Binary(bytes) => serde_json::from_slice(bytes),
        };
        value.map_err(|error| Error::Json(error.to_string()))
    }
}

impl From<&str> for Message {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

impl From<String> for Message {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<Vec<u8>> for Message {
    fn from(bytes: Vec<u8>) -> Self {
        Self::Binary(bytes)
    }
}

/// Receives what happens to a WebSocket, on any thread. It is dropped when the socket is.
pub trait Listen: Send {
    fn open(&mut self);

    fn message(&mut self, message: Message);

    /// Ends the connection: without an error when either side closed it.
    fn closed(self: Box<Self>, result: Result<()>);
}

/// A WebSocket that is open or on its way to be; dropping it closes it.
pub trait Socket: Send {
    /// Sends a message, after the ones before it. It does not block.
    fn send(&self, message: Message);
}

/// Opens a WebSocket without blocking. Of the request, the URL, the headers and the timeout count.
pub type Connector = fn(Request, Box<dyn Listen>) -> Box<dyn Socket>;
