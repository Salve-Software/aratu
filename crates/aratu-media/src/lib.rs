//! Sounds and films, played by the system. Linux and Windows play none yet.
#![cfg_attr(
    any(target_vendor = "apple", target_os = "android"),
    expect(
        unsafe_code,
        reason = "the players of the systems are Objective-C and Java"
    )
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
mod controls;
mod engine;
mod event;
#[cfg(any(target_os = "android", test))]
mod labels;
mod playback;
mod player;
mod session;
mod sound;
mod source;
mod test_phone;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod unsupported;
mod video;

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_vendor = "apple")]
use apple as platform;
/// What the player of a system is told and tells, for a test of it that needs the main thread.
#[doc(hidden)]
pub mod of_system {
    #[cfg(target_vendor = "apple")]
    pub use crate::apple::{Engine, controls::information_on, sounds::Voices};
    pub use crate::controls::{Doing, Shown};
    pub use crate::engine::SystemEngine;
    pub use crate::event::{Event, Loaded, Tell, Told};
    pub use crate::source::{Place, write_once};
}

pub use controls::{MediaButton, NowPlaying};
pub use event::Error;
pub use playback::PlayerState;
pub use player::Player;
pub use sound::Sound;
pub use source::MediaSource;
pub use test_phone::{
    Playing, begin_call, end_call, load_with, now_playing, played, playing, press, pull_headphones,
};
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use unsupported as platform;
pub use video::{Video, video};
