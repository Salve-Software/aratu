use aratu_components::{list_row, swipe_action, swipeable};
use aratu_ui::{Appearance, Element, Rgba, Signal, column, list, safe_area, signal};

use crate::ink::{Pixel, frame, middle, pixels};
use crate::phone::{USUAL, open};

fn luminance(pixel: Pixel) -> f32 {
    let linear = |channel: u8| {
        let part = f32::from(channel) / 255.0;
        if part <= 0.04045 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(pixel[0]) + 0.7152 * linear(pixel[1]) + 0.0722 * linear(pixel[2])
}

#[test]
fn the_name_of_an_action_can_be_read_on_a_color_of_the_app() {
    let blue = Rgba::hex(0x1d4ed8);
    for appearance in [Appearance::Light, Appearance::Dark] {
        let mut app = open(USUAL, move || {
            let archive = swipe_action("Archive", || {}).color(blue);
            let row = swipeable(list_row("Tide")).trailing(archive);
            column().padding_edges(safe_area).child(row)
        });
        app.set_appearance(appearance);
        let [_, y] = middle(frame(&app, "Tide"));
        app.drag([300.0, y], [230.0, y], 0.5);
        app.settle();
        let place = frame(&app, "Archive");
        let fill = luminance(blue.0);
        let contrast = |pixel: Pixel| {
            let ink = luminance(pixel);
            (ink.max(fill) + 0.05) / (ink.min(fill) + 0.05)
        };
        let best = pixels(&mut app, place).into_iter().map(contrast);
        let best = best.fold(1.0, f32::max);
        assert!(best >= 4.5, "{appearance:?}: a contrast of {best:.2}");
    }
}

#[test]
fn a_row_that_is_swiped_is_also_moved_by_a_screen_reader() {
    let boats = signal(vec!["Albatross", "Barnacle", "Curlew"]);
    let name = move |index| boats.with(|boats| boats[index]);
    let mut app = open(USUAL, move || {
        let row = move |index: Signal<usize>| {
            let delete = swipe_action("Delete", || {});
            let content = list_row(move || name(index.get()));
            Element::from(swipeable(content).trailing(delete))
        };
        let rows = list(move || boats.with(Vec::len), 50.0, row).keys(name);
        rows.reorderable(move |from, to| {
            boats.update(|boats| {
                let boat = boats.remove(from);
                boats.insert(to, boat);
            });
        })
    });
    app.act("Albatross", "Move down");
    assert_eq!(boats.get(), ["Barnacle", "Albatross", "Curlew"]);
}
