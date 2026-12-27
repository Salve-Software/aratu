//! What the phone does for an app while it asks for it: a screen that stays on, no bars, a word about
//! the network, and the question for a rating.

use aratu::components::list_row;
use aratu::system::{keep_awake, request_review};
use aratu::{Element, hide_system_bars, is_online, safe_area, signal};

use crate::section;

pub(crate) fn device() -> Element {
    let (stays_on, is_bare) = (signal(false), signal(false));
    keep_awake(stays_on);
    hide_system_bars(is_bare);
    let network = list_row(|| {
        let word = if is_online() { "a" } else { "no" };
        format!("There is {word} network")
    });
    let room = list_row(|| {
        let area = safe_area();
        format!(
            "Clear of the bars: {} above, {} below",
            area.top, area.bottom
        )
    });
    let rows = [
        network,
        list_row("Keep the screen on").switch(stays_on),
        list_row("Hide the bars").switch(is_bare),
        room,
        list_row("Ask for a rating").on_tap(request_review),
    ];
    section("The phone", rows.map(Element::from))
}
