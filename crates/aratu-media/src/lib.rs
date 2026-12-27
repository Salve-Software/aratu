//! Sounds and films, played by the system. Linux and Windows play none yet.

mod engine;
mod event;
mod playback;
mod player;
mod source;
mod test_phone;
mod unsupported;

pub use event::Error;
pub use playback::PlayerState;
pub use player::Player;
pub use source::MediaSource;
pub use test_phone::{Playing, load_with, played, playing};
use unsupported as platform;
