//! The samples of the gallery. Each has a file, which is also the code that its screen shows.

mod avatar;
mod badge;
mod button;
mod calendar;
mod calendar_view;
mod card;
mod checkbox;
mod context_menu;
mod dialog;
mod disabled;
mod empty_state;
mod floating;
mod icon;
mod icon_button;
mod list_row;
mod looks;
mod masked_field;
mod menu;
mod nav_bar;
mod number_field;
mod paste_button;
mod progress_bar;
mod radio_group;
mod refreshable;
mod reorder;
mod search_field;
mod segmented;
mod sheet;
mod slider;
mod spinner;
mod stepper;
mod stops;
mod swipe;
mod switch;
mod tab_view;
mod text;
mod text_field;
mod theme;
mod time_picker;
mod toast;
mod wheel;

use aratu::Element;

#[derive(Clone, Copy)]
pub(crate) struct Sample {
    pub(crate) name: &'static str,
    pub(crate) summary: &'static str,
    pub(crate) source: &'static str,
    pub(crate) build: fn() -> Element,
}

const fn sample(
    name: &'static str,
    summary: &'static str,
    source: &'static str,
    build: fn() -> Element,
) -> Sample {
    Sample {
        name,
        summary,
        source,
        build,
    }
}

const ACTIONS: &[Sample] = &[
    sample(
        "Button",
        "Does something, can be busy with it, and says when it cannot.",
        include_str!("samples/button.rs"),
        button::sample,
    ),
    sample(
        "Icon button",
        "An action that everyone knows by its icon. Screen readers say its name.",
        include_str!("samples/icon_button.rs"),
        icon_button::sample,
    ),
    sample(
        "Paste button",
        "Hands over what was copied. An iPhone draws it, and then asks nobody whether the app may.",
        include_str!("samples/paste_button.rs"),
        paste_button::sample,
    ),
    sample(
        "Menu",
        "Actions that are seldom needed, and choices, next to what opened them.",
        include_str!("samples/menu.rs"),
        menu::sample,
    ),
    sample(
        "Context menu",
        "What can be done with one thing, where a finger is held on it.",
        include_str!("samples/context_menu.rs"),
        context_menu::sample,
    ),
];

const CHOICES: &[Sample] = &[
    sample(
        "Switch",
        "Turns something on at once.",
        include_str!("samples/switch.rs"),
        switch::sample,
    ),
    sample(
        "Checkbox",
        "Marks what is wanted, among other answers of a form.",
        include_str!("samples/checkbox.rs"),
        checkbox::sample,
    ),
    sample(
        "Radio group",
        "One of a few options, all in sight.",
        include_str!("samples/radio_group.rs"),
        radio_group::sample,
    ),
    sample(
        "Segmented control",
        "One of a few ways to see the same thing.",
        include_str!("samples/segmented.rs"),
        segmented::sample,
    ),
    sample(
        "Slider",
        "An amount, by drag or by tap, in steps if they are few.",
        include_str!("samples/slider.rs"),
        slider::sample,
    ),
    sample(
        "Stepper",
        "A number that is changed by a few. A button that is held goes on.",
        include_str!("samples/stepper.rs"),
        stepper::sample,
    ),
    sample(
        "Wheel",
        "One of many values in an order.",
        include_str!("samples/wheel.rs"),
        wheel::sample,
    ),
    sample(
        "Disabled",
        "What cannot be changed now looks so, and a screen reader says it.",
        include_str!("samples/disabled.rs"),
        disabled::sample,
    ),
];

const DATES: &[Sample] = &[
    sample(
        "Calendar",
        "A day, in the language and the week of the user.",
        include_str!("samples/calendar.rs"),
        calendar::sample,
    ),
    sample(
        "Calendar of what was done",
        "A month that shows something for each day, and in which none is chosen.",
        include_str!("samples/calendar_view.rs"),
        calendar_view::sample,
    ),
    sample(
        "Calendar with prices",
        "What each day costs, what is booked, and the nights that were chosen.",
        include_str!("samples/looks.rs"),
        looks::sample,
    ),
    sample(
        "Time picker",
        "An hour and its minutes, in 12 or 24 hours as the user has them.",
        include_str!("samples/time_picker.rs"),
        time_picker::sample,
    ),
];

const WORDS: &[Sample] = &[
    sample(
        "Texts",
        "The sizes of a screen, in the colors of the theme.",
        include_str!("samples/text.rs"),
        text::sample,
    ),
    sample(
        "Icon",
        "The usual ones are there, in the color and at the size of what is around them.",
        include_str!("samples/icon.rs"),
        icon::sample,
    ),
    sample(
        "Text field",
        "A line to write, with a name, a hint and what is wrong with it.",
        include_str!("samples/text_field.rs"),
        text_field::sample,
    ),
    sample(
        "Number field",
        "A number in a range. It tells what is wrong with it, and has the comma of its user.",
        include_str!("samples/number_field.rs"),
        number_field::sample,
    ),
    sample(
        "Masked field",
        "The signs of a phone number, a card or a plate come between what is typed.",
        include_str!("samples/masked_field.rs"),
        masked_field::sample,
    ),
    sample(
        "Search field",
        "What to look for. The return key searches, and a button clears it.",
        include_str!("samples/search_field.rs"),
        search_field::sample,
    ),
];

const LISTS: &[Sample] = &[
    sample(
        "Card",
        "Puts together what belongs together.",
        include_str!("samples/card.rs"),
        card::sample,
    ),
    sample(
        "List row",
        "A line of a list, with an icon, a second text, a value, a switch or an arrow.",
        include_str!("samples/list_row.rs"),
        list_row::sample,
    ),
    sample(
        "Badge",
        "How many there are of something new, in a row or on an icon.",
        include_str!("samples/badge.rs"),
        badge::sample,
    ),
    sample(
        "Avatar",
        "A picture of somebody, or the first letters of the name while there is none.",
        include_str!("samples/avatar.rs"),
        avatar::sample,
    ),
    sample(
        "Pull to refresh",
        "Loads a list again when it is pulled down and let go.",
        include_str!("samples/refreshable.rs"),
        refreshable::sample,
    ),
    sample(
        "Swipe actions",
        "What a row can do, beside it. A long swipe does the first of a side.",
        include_str!("samples/swipe.rs"),
        swipe::sample,
    ),
    sample(
        "Rows in order",
        "Hold a row, or take it by its handle, and put it in another place.",
        include_str!("samples/reorder.rs"),
        reorder::sample,
    ),
];

const OVER_THE_APP: &[Sample] = &[
    sample(
        "Sheet",
        "A task apart from the screen, which stays behind it.",
        include_str!("samples/sheet.rs"),
        sheet::sample,
    ),
    sample(
        "Sheet with stops",
        "One with a list, half open at first. The same drag opens it whole and scrolls the list.",
        include_str!("samples/stops.rs"),
        stops::sample,
    ),
    sample(
        "Floating sheet",
        "One of glass that floats over the app until it is whole, as those of iOS 26.",
        include_str!("samples/floating.rs"),
        floating::sample,
    ),
    sample(
        "Dialog",
        "A question that has to be answered before going on.",
        include_str!("samples/dialog.rs"),
        dialog::sample,
    ),
    sample(
        "Toast",
        "Tells what has just happened, lets one take it back, and leaves by itself.",
        include_str!("samples/toast.rs"),
        toast::sample,
    ),
];

const PROGRESS: &[Sample] = &[
    sample(
        "Empty, failed, loading",
        "What a page shows in place of its content, and what to do about it.",
        include_str!("samples/empty_state.rs"),
        empty_state::sample,
    ),
    sample(
        "Progress bar",
        "How much is done, when it is known.",
        include_str!("samples/progress_bar.rs"),
        progress_bar::sample,
    ),
    sample(
        "Spinner",
        "Something is being done, and nobody knows for how long.",
        include_str!("samples/spinner.rs"),
        spinner::sample,
    ),
];

const NAVIGATION: &[Sample] = &[
    sample(
        "Navigation bar",
        "The name of a screen, the way back and its actions.",
        include_str!("samples/nav_bar.rs"),
        nav_bar::sample,
    ),
    sample(
        "Tabs",
        "The main places of an app. Each keeps its state.",
        include_str!("samples/tab_view.rs"),
        tab_view::sample,
    ),
    sample(
        "Theme",
        "The colors and the corners of every component, light and dark.",
        include_str!("samples/theme.rs"),
        theme::sample,
    ),
];

pub(crate) const GROUPS: &[(&str, &[Sample])] = &[
    ("Actions", ACTIONS),
    ("Choices", CHOICES),
    ("Dates", DATES),
    ("Words", WORDS),
    ("Lists", LISTS),
    ("Over the app", OVER_THE_APP),
    ("Progress", PROGRESS),
    ("The whole app", NAVIGATION),
];

pub(crate) fn find(name: &str) -> Option<Sample> {
    let mut all = GROUPS.iter().flat_map(|(_, samples)| *samples);
    all.find(|sample| sample.name == name).copied()
}
