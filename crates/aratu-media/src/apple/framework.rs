//! The frameworks of the players, which are loaded with the first of them. Linked, they would be loaded as
//! each app that may play something starts.

use std::sync::Once;

use aratu_system::load_system_framework;

pub(crate) fn load_players() {
    static LOADED: Once = Once::new();
    LOADED.call_once(|| load_system_framework("AVFoundation"));
}

pub(super) fn load_controls() {
    static LOADED: Once = Once::new();
    LOADED.call_once(|| load_system_framework("MediaPlayer"));
}
