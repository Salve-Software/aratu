//! Sounds and films, played by the system. Linux and Windows play none yet.

mod controls;
mod engine;
mod event;
mod playback;
mod player;
mod session;
mod sound;
mod source;
mod test_phone;
mod unsupported;
mod video;

pub use controls::{MediaButton, NowPlaying};
pub use event::Error;
pub use playback::PlayerState;
pub use player::Player;
pub use sound::Sound;
pub use source::MediaSource;
pub use test_phone::{
    Playing, begin_call, end_call, load_with, now_playing, played, playing, press, pull_headphones,
};
use unsupported as platform;
pub use video::{Video, video};
