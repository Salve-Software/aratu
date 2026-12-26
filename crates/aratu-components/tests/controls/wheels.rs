use aratu_ui::{Headless, column, safe_area, signal};

use crate::phone::{USUAL, open};
use aratu_components::wheel;

fn names_wheel(selected: usize, names: &'static [&'static str]) -> Headless {
    open(USUAL, move || {
        let wheel = wheel(signal(selected), names.len(), move |index| {
            names[index].to_owned()
        });
        column().padding_edges(safe_area).child(wheel.label("Name"))
    })
}

#[test]
fn a_wheel_with_no_items_is_empty() {
    let app = names_wheel(0, &[]);
    assert_eq!(app.find("Name").expect("the wheel").value, "");
}

#[test]
fn a_wheel_reads_its_last_item_for_a_selection_past_it() {
    let app = names_wheel(5, &["Ana", "Bruno", "Clara"]);
    assert_eq!(app.find("Name").expect("the wheel").value, "Clara");
}
