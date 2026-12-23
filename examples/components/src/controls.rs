//! Each control, one below the other.

use std::time::Duration;

use aratu::components::{
    ButtonKind, body, button, caption, card, checkbox, dialog, heading, icon_button, menu, nav_bar,
    progress_bar, radio_group, segmented, sheet, slider, spinner, switch,
};
use aratu::{Align, Element, Icon, Signal, column, element_ref, row, signal, sleep, spawn};

use crate::{Message, dates, page};

const MORE: Icon = Icon::new(include_str!("../icons/more.svg"));
const SHARE: Icon = Icon::new(include_str!("../icons/share.svg"));
const EDIT: Icon = Icon::new(include_str!("../icons/edit.svg"));

pub(crate) fn screen(message: Message) -> Element {
    let volume = signal(0.4);
    let content = column()
        .gap(16.0)
        .child(buttons(message))
        .child(choices())
        .child(dates::section())
        .child(progress(volume))
        .child(over_the_app(message));
    page(nav_bar("Controls"), content)
}

fn section(title: &'static str) -> Element {
    card().child(heading(title))
}

fn buttons(message: Message) -> Element {
    let is_saving = signal(false);
    let save = move || {
        is_saving.set(true);
        spawn(async move {
            sleep(Duration::from_millis(1_200)).await;
            is_saving.set(false);
            message.set(Some("Saved".into()));
        });
    };
    let save = button("Save").on_tap(save).busy(move || is_saving.get());
    let pair = [
        button("Secondary").kind(ButtonKind::Secondary),
        button("Delete").kind(ButtonKind::Danger),
    ];
    let small = row()
        .gap(10.0)
        .child(button("Small").small())
        .child(button("Plain").small().kind(ButtonKind::Plain))
        .child(button("Disabled").small().disabled(|| true));
    section("Buttons")
        .child(save)
        .child(
            row()
                .gap(10.0)
                .children(pair.map(|button| Element::from(button).flex(1.0))),
        )
        .child(small)
}

fn choices() -> Element {
    let (is_on, is_checked) = (signal(true), signal(true));
    let (size, range) = (signal(1), signal(0));
    let wifi = row()
        .align(Align::Center)
        .child(body("Wi-Fi").flex(1.0))
        .child(switch(is_on).label("Wi-Fi"));
    section("Choices")
        .child(wifi)
        .child(checkbox("Remember this device", is_checked))
        .child(radio_group(size, ["Small", "Medium", "Large"]))
        .child(segmented(range, ["Day", "Week", "Month"]))
}

fn progress(volume: Signal<f32>) -> Element {
    section("Progress")
        .child(slider(volume).label("Volume"))
        .child(progress_bar(move || volume.get()))
        .child(
            row()
                .gap(12.0)
                .align(Align::Center)
                .child(spinner())
                .child(caption("Loading")),
        )
}

fn over_the_app(message: Message) -> Element {
    let (has_sheet, has_dialog, has_menu) = (signal(false), signal(false), signal(false));
    let anchor = element_ref();
    let say = move |text: &'static str| move || message.set(Some(text.into()));
    let opened = row()
        .gap(10.0)
        .align(Align::Center)
        .child(button("Sheet").small().on_tap(move || has_sheet.set(true)))
        .child(
            button("Dialog")
                .small()
                .on_tap(move || has_dialog.set(true)),
        )
        .child(row().flex(1.0))
        .child(icon_button(MORE, "More", move || has_menu.set(true)).reference(anchor));
    let options = menu(has_menu, anchor)
        .item_with_icon(SHARE, "Share", say("Shared"))
        .item_with_icon(EDIT, "Rename", say("Renamed"))
        .danger_item("Delete", move || has_dialog.set(true));
    let question = dialog(has_dialog, "Delete the note?")
        .message("It cannot be undone.")
        .action("Keep", ButtonKind::Secondary, || {})
        .action("Delete", ButtonKind::Danger, say("Deleted"));
    section("Over the app")
        .child(opened)
        .child(options)
        .child(question)
        .child(sheet(has_sheet, move || sheet_content(has_sheet)))
}

fn sheet_content(is_open: Signal<bool>) -> Element {
    column()
        .gap(14.0)
        .child(heading("A sheet"))
        .child(body("Drag it down, tap outside or go back to close it."))
        .child(button("Done").on_tap(move || is_open.set(false)))
}
