use aratu_components::nav_bar;
use aratu_ui::{Icon, column};

use crate::ink::frame;
use crate::phone::{SMALL, open};

const NO_ICON: Icon = Icon::new("");

#[test]
fn a_title_takes_the_room_that_is_free() {
    let app = open(SMALL, || {
        let bar = nav_bar("Shopping list").on_back(|| {});
        let bar = bar
            .action(NO_ICON, "Share", || {})
            .action(NO_ICON, "Edit", || {});
        column().child(bar.action(NO_ICON, "More", || {}))
    });
    let title = frame(&app, "Shopping list")[2];
    let free = frame(&app, "Share")[0] - 48.0;
    assert!(title >= 100.0, "it has {title} of {free} points");
}
