use aratu_components::segmented;
use aratu_ui::{Headless, Signal, column, safe_area, signal};

use crate::ink::{bounds, frame};
use crate::phone::{Phone, SMALL, USUAL, enlarge, open};

fn segments(
    phone: Phone,
    scale: f32,
    selected: Signal<usize>,
    names: &'static [&'static str],
) -> Headless {
    let mut app = open(phone, move || {
        let control = segmented(selected, names.to_vec());
        column()
            .padding_edges(safe_area)
            .child(column().padding(16.0).child(control))
    });
    enlarge(&mut app, scale);
    app.settle();
    app
}

#[test]
fn the_names_of_segments_do_not_touch() {
    let mails: &[&str] = &["All", "Unread", "Flagged", "Mentions", "Archived"];
    let accounts: &[&str] = &["Transactions", "Statements", "Documents"];
    for (phone, scale, names) in [
        (SMALL, 1.0, mails),
        (USUAL, 1.3, mails),
        (USUAL, 2.0, accounts),
    ] {
        let mut app = segments(phone, scale, signal(0), names);
        for name in &names[2..] {
            let [x, y, _, height] = frame(&app, name);
            let border = [x - 1.0, y, 2.0, height];
            let letters = bounds(&mut app, border, |pixel| pixel[1] < 120);
            assert_eq!(letters, None, "{} at {scale}, before {name:?}", phone.name);
        }
    }
}

#[test]
fn the_thumb_stays_in_the_control() {
    let mut app = segments(SMALL, 1.0, signal(3), &["Day", "Week", "Month"]);
    let beside = [306.0, 36.0, 14.0, 40.0];
    let thumb = bounds(&mut app, beside, |pixel| pixel[..3] != [245, 247, 246]);
    assert_eq!(thumb, None, "the control ends at 304");
}
