//! What `look` says of what can be tapped, written in or scrolled, and of images.

use aratu_components::{
    ButtonKind, badge, button, calendar, card, dialog, icon_button, list_row, loading_state,
    nav_bar, stepper, swipe_action, swipeable, switch, tab_view, text_field, toast, wheel,
};
use aratu_explorer::{Phone, Rule, look};
use aratu_ui::{
    Date, Element, Insets, Justify, Rgba, Role, Signal, column, icon, image, images, list, list_of,
    rich, row, safe_area, scroll, show, signal, span, text,
};

use crate::{STAR, page, plain_button, rules_of, shown};

fn sea() -> Element {
    image(images::blank([60, 40], Rgba::hex(0x1d4e57))).size(120.0, 80.0)
}

#[test]
fn a_button_that_a_finger_misses_is_too_small() {
    let close = |side: f32| {
        move || {
            let close = row()
                .size(side, side)
                .center()
                .on_tap(|| {})
                .accessibility_label("Close");
            page().child(row().child(close.child(icon(STAR).font_size(16.0))))
        }
    };
    assert_eq!(rules_of(close(24.0)), [Rule::SmallControl]);
    assert_eq!(rules_of(close(44.0)), []);
}

#[test]
fn buttons_that_run_out_of_their_card_are_told() {
    let steps = |wraps: bool| {
        move || {
            let step = |name: &'static str| button(name).on_tap(|| {});
            let steps = row()
                .gap(8.0)
                .children(["−10", "−1", "+1", "+10"].map(step));
            let steps = if wraps { steps.wrap() } else { steps };
            page().child(card().width(250.0).child(steps))
        }
    };
    assert_eq!(rules_of(steps(true)), []);
    assert_eq!(rules_of(steps(false)), [Rule::Overflow]);
}

#[test]
fn a_badge_over_the_corner_of_its_button_is_meant_so() {
    let bell = || {
        let bell = badge(3).on(icon_button(STAR, "Messages", || {}));
        page().child(card().child(row().child(bell)))
    };
    assert_eq!(rules_of(bell), []);
}

#[test]
fn the_days_of_a_week_may_be_narrow() {
    let day_button = |day: i32| {
        let button = row().flex(1.0).height(42.0).center().on_tap(|| {});
        let button = button.accessibility_role(Role::Button);
        button.child(text(day))
    };
    let days = move || page().child(row().padding(12.0).children((1..=9).map(day_button)));
    assert_eq!(rules_of(days), []);
}

#[test]
fn the_first_week_of_a_calendar_may_be_as_narrow_as_the_others() {
    let mut app = shown(|| {
        let day = signal(Some(Date::new(2026, 1, 15).expect("a day")));
        page().child(calendar(day))
    });
    Phone::Small.give_to(&mut app);
    assert_eq!(look(&mut app), []);
}

#[test]
fn a_wheel_with_a_name_needs_none_for_each_of_its_values() {
    let sizes = || {
        let size = wheel(signal(2), 6, |at| format!("Size {at}"));
        page().child(size.label("Size"))
    };
    assert_eq!(rules_of(sizes), []);
}

#[test]
fn a_row_that_was_swiped_is_covered_on_purpose() {
    let mut app = shown(|| {
        let row = list_row("Santos").on_tap(|| {});
        page().child(swipeable(row).trailing(swipe_action("Remove", || {})))
    });
    app.drag([300.0, 90.0], [180.0, 90.0], 0.3);
    app.settle();
    assert!(app.find("Santos").is_some(), "it is still there");
    assert_eq!(look(&mut app), []);
}

#[test]
fn an_action_of_a_row_that_fills_the_window_is_in_reach() {
    let mut app = shown(|| {
        let note = column().height(640.0).child(text("Santos")).on_tap(|| {});
        page().child(swipeable(note).trailing(swipe_action("Remove", || {})))
    });
    app.drag([300.0, 400.0], [180.0, 400.0], 0.3);
    app.settle();
    assert!(app.find("Remove").is_some(), "it is open");
    assert_eq!(look(&mut app), []);
}

#[test]
fn a_button_that_is_half_under_another_one_can_still_be_touched() {
    let fan = || {
        let button = |name: &'static str, left: f32| {
            let button = plain_button(name).absolute().left(left).top(0.0);
            button.width(160.0).background(Rgba::hex(0xdde6e3))
        };
        let actions = row().height(48.0).child(button("Archive", 0.0));
        page().child(actions.child(button("Delete", 100.0)))
    };
    let mut app = shown(fan);
    let findings = look(&mut app);
    let rules: Vec<Rule> = findings.iter().map(|finding| finding.rule).collect();
    assert!(!rules.contains(&Rule::OutOfReach), "{findings:?}");
}

#[test]
fn a_text_to_tap_needs_some_height() {
    let link = |padding: f32| {
        move || {
            let link = text("Try again")
                .on_tap(|| {})
                .accessibility_role(Role::Button);
            page().child(row().child(link.padding(padding)))
        }
    };
    assert_eq!(rules_of(link(0.0)), [Rule::SmallControl]);
    assert_eq!(rules_of(link(8.0)), []);
}

#[test]
fn a_link_in_a_sentence_is_as_low_as_the_sentence() {
    let terms = || {
        let words = vec![
            span("By going on you agree to the "),
            span("terms").on_tap(|| {}),
        ];
        page().child(rich(words))
    };
    assert_eq!(rules_of(terms), []);
}

#[test]
fn a_button_is_not_under_the_home_indicator() {
    let bottom = |room: f32| {
        move || {
            let button = plain_button("Send")
                .absolute()
                .left(16.0)
                .right(16.0)
                .bottom(room);
            column()
                .fill()
                .child(button.background(Rgba::hex(0xdde6e3)))
        }
    };
    assert_eq!(rules_of(bottom(0.0)), [Rule::UnderBars]);
    assert_eq!(rules_of(bottom(40.0)), []);
}

#[test]
fn a_title_is_not_under_the_status_bar() {
    let title = |top: f32| move || column().fill().padding(top).child(text("Harbors"));
    assert_eq!(rules_of(title(16.0)), [Rule::UnderBars]);
    assert_eq!(rules_of(title(64.0)), []);
}

#[test]
fn a_list_is_fine_wherever_it_is_scrolled_to() {
    let position = signal(0.0);
    let line = || row().height(1.0).background(Rgba::hex(0xd0d7de));
    let boat = move |at: Signal<usize>| {
        let name = text(move || format!("Boat {}", at.get())).padding(16.0);
        column()
            .height(52.0)
            .on_tap(|| {})
            .child(name.flex(1.0))
            .child(line())
    };
    let boats = move || {
        column()
            .fill()
            .child(list(|| 100, 52.0, boat).flex(1.0).position(position))
    };
    let mut app = shown(boats);
    for tenth in 1_000..1_530 {
        position.set(f64::from(tenth) / 10.0);
        assert_eq!(look(&mut app), [], "at {}", position.get_untracked());
    }
}

#[test]
fn a_page_that_is_longer_than_the_window_has_to_scroll() {
    let lines = || (0..60).map(|line| text(format!("Line {line}")));
    let fixed = move || page().children(lines());
    assert!(rules_of(fixed).contains(&Rule::OutOfReach));
    let scrolls = move || {
        let around = || safe_area() + Insets::all(16.0);
        scroll().fill().padding_edges(around).children(lines())
    };
    assert_eq!(rules_of(scrolls), []);
}

#[test]
fn a_button_past_the_side_of_the_window_is_out_of_reach() {
    let bar = || {
        let names = [
            "Fruit",
            "Vegetables",
            "Bakery",
            "Drinks",
            "Cleaning",
            "Garden",
        ];
        let button = |name| plain_button(name).padding(12.0).shrink(0.0);
        page().child(row().gap(8.0).children(names.map(button)))
    };
    assert!(rules_of(bar).contains(&Rule::OutOfReach));
}

#[test]
fn a_field_that_the_keyboard_covers_is_out_of_reach() {
    let form = |follows_keyboard: bool| {
        move || {
            let field = text_field(signal(String::new()))
                .label("Name")
                .focused(signal(true));
            let room = move || {
                if follows_keyboard {
                    safe_area()
                } else {
                    Insets::all(34.0)
                }
            };
            let field = column().padding(16.0).child(field);
            column()
                .fill()
                .padding_edges(room)
                .child(row().flex(1.0))
                .child(field)
        }
    };
    assert_eq!(rules_of(form(false)), [Rule::OutOfReach]);
    assert_eq!(rules_of(form(true)), []);
}

#[test]
fn tabs_go_under_the_keyboard_on_purpose() {
    let tabs = || {
        let search = || {
            page().child(
                text_field(signal(String::new()))
                    .label("Search")
                    .focused(signal(true)),
            )
        };
        let tabs = tab_view(signal(0)).tab(STAR, "Search", search);
        tabs.tab(STAR, "Map", || page().child(text("Map"))).into()
    };
    assert_eq!(rules_of(tabs), []);
}

#[test]
fn a_button_behind_another_element_is_out_of_reach() {
    let under = |height: f32| {
        move || {
            let bar = row()
                .absolute()
                .left(0.0)
                .right(0.0)
                .top(0.0)
                .height(height);
            let bar = bar.background(Rgba::hex(0xdde6e3));
            page().child(plain_button("Send").width(200.0)).child(bar)
        }
    };
    assert_eq!(rules_of(under(130.0)), [Rule::OutOfReach]);
    assert_eq!(rules_of(under(60.0)), []);
}

#[test]
fn a_toast_covers_what_is_under_it_for_a_while() {
    let saved = || {
        let page = page().justify(Justify::End);
        let message = signal(Some("Changes saved".to_owned()));
        page.child(plain_button("Delete").min_height(120.0))
            .child(toast(message))
    };
    assert_eq!(rules_of(saved), []);
}

#[test]
fn a_field_that_was_scrolled_under_the_keyboard_can_be_scrolled_back() {
    let mut app = shown(|| {
        let lines = |count: i32| (0..count).map(|line| text(format!("Line {line}")).height(40.0));
        let field = text_field(signal(String::new())).label("Name");
        scroll()
            .fill()
            .padding_edges(|| safe_area() + Insets::all(16.0))
            .children(lines(14))
            .child(field)
            .children(lines(2))
    });
    app.scroll_to("Name");
    app.tap("Name");
    app.settle();
    app.drag([200.0, 100.0], [200.0, 420.0], 0.4);
    app.settle();
    assert_eq!(look(&mut app), []);
}

#[test]
fn a_button_that_does_nothing_is_told() {
    let send = |does_it: bool| {
        move || {
            let send = row().height(48.0).center().child(text("Send"));
            let send = send.accessibility_role(Role::Button);
            page().child(if does_it { send.on_tap(|| {}) } else { send })
        }
    };
    assert_eq!(rules_of(send(false)), [Rule::DeadButton]);
    assert_eq!(rules_of(send(true)), []);
    let guests = || page().child(list_row("Guests").stepper(stepper(signal(2))));
    assert_eq!(rules_of(guests), [], "it is changed by a swipe");
}

#[test]
fn an_empty_list_that_says_nothing_is_told() {
    let harbors = |words: Option<&'static str>| {
        move || {
            let rows = list(|| 0, 48.0, |_| row()).flex(1.0);
            let content = match words {
                Some(words) => column().flex(1.0).center().child(text(words)),
                None => rows,
            };
            let bar = row().padding(16.0).child(crate::title("Harbors"));
            column()
                .fill()
                .padding_edges(safe_area)
                .child(bar)
                .child(content)
        }
    };
    assert_eq!(rules_of(harbors(None)), [Rule::NothingToSee]);
    assert_eq!(rules_of(harbors(Some("No harbors yet"))), []);
    let words_above = || {
        let words = text("No harbors yet. Pull down to ask again.");
        let rows = list(|| 0, 48.0, |_| row()).flex(1.0);
        page()
            .child(crate::title("Harbors"))
            .child(words)
            .child(rows)
    };
    assert_eq!(rules_of(words_above), []);
    let waits_above = || {
        let boats = list_of(Vec::<&str>::new, |name| *name, |name| text(name));
        let waits = show(|| true, || loading_state().into());
        let content = column().child(waits).child(boats.flex(1.0));
        aratu_components::page("Harbors").filled_by(content).into()
    };
    assert_eq!(rules_of(waits_above), [], "what turns says that it waits");
}

#[test]
fn what_closes_a_menu_or_a_dialog_covers_the_rest_on_purpose() {
    let veiled = |color: Rgba| {
        move || {
            let veil = row().absolute().inset(0.0).on_tap(|| {}).background(color);
            page().child(plain_button("Send")).child(veil)
        }
    };
    assert_eq!(rules_of(veiled(Rgba::BLACK.with_opacity(0.1))), []);
    let beside_a_menu = || {
        let send = row().child(plain_button("Send"));
        let closes = row().absolute().inset(0.0).on_tap(|| {});
        page().child(send.child(closes))
    };
    assert_eq!(rules_of(beside_a_menu), []);
}

#[test]
fn what_is_behind_a_dialog_is_not_out_of_reach() {
    let asked = || {
        let question = dialog(signal(true), "Delete this book?").message("It is gone for good.");
        let question = question.action("Keep it", ButtonKind::Secondary, || {});
        let page = page().child(button("Delete").on_tap(|| {}));
        page.child(question.action("Delete", ButtonKind::Danger, || {}))
    };
    assert_eq!(rules_of(asked), []);
}

#[test]
fn two_buttons_in_one_place_overlap() {
    let pair = |margin: f32| {
        move || {
            let edit = plain_button("Edit");
            page()
                .child(edit)
                .child(plain_button("Delete").margin_edges(Insets::top(margin)))
        }
    };
    assert_eq!(rules_of(pair(-20.0)), [Rule::Overlap]);
    assert_eq!(rules_of(pair(8.0)), []);
}

#[test]
fn an_icon_to_tap_needs_a_name() {
    let add = |name: Option<&'static str>| {
        move || {
            let add = row()
                .size(48.0, 48.0)
                .center()
                .on_tap(|| {})
                .child(icon(STAR));
            let add = match name {
                Some(name) => add.accessibility_label(name),
                None => add,
            };
            page().child(row().child(add))
        }
    };
    assert_eq!(rules_of(add(None)), [Rule::UnnamedControl]);
    assert_eq!(rules_of(add(Some("Add"))), []);
}

#[test]
fn the_ground_of_what_is_tapped_may_have_its_name() {
    let island = |has_name: bool| {
        move || {
            let ground = row().absolute().inset(0.0).background(Rgba::hex(0x1d4e57));
            let ground = if has_name {
                ground.accessibility_label("The island")
            } else {
                ground
            };
            let pin = row().size(20.0, 20.0).background(Rgba::WHITE);
            let island = row().height(200.0).on_double_tap(|_| ());
            page().child(island.child(ground).child(pin))
        }
    };
    assert_eq!(rules_of(island(false)), [Rule::UnnamedControl]);
    assert_eq!(rules_of(island(true)), []);
}

#[test]
fn a_switch_and_a_field_need_a_name() {
    let settings = |has_names: bool| {
        move || {
            let (is_on, name) = (signal(false), signal(String::new()));
            let (toggle, field) = if has_names {
                (
                    switch(is_on).label("Remind me"),
                    text_field(name).label("Name"),
                )
            } else {
                (switch(is_on), text_field(name))
            };
            page().child(row().child(toggle)).child(field)
        }
    };
    assert_eq!(
        rules_of(settings(false)),
        [Rule::UnnamedControl, Rule::UnnamedControl]
    );
    assert_eq!(rules_of(settings(true)), []);
}

#[test]
fn an_image_needs_a_description() {
    assert_eq!(rules_of(|| page().child(sea())), [Rule::UndescribedImage]);
    assert_eq!(
        rules_of(|| page().child(sea().accessibility_label("The sea"))),
        []
    );
}

#[test]
fn an_image_that_only_decorates_needs_no_description() {
    assert_eq!(rules_of(|| page().child(sea().accessibility_hidden())), []);
}

#[test]
fn an_image_behind_a_text_or_in_a_card_with_a_name_needs_no_description() {
    let behind = || {
        let sea = sea().absolute().left(0.0).top(0.0);
        let name = text("Bonete").color(Rgba::WHITE).relative();
        page().child(
            column()
                .size(120.0, 80.0)
                .padding(12.0)
                .child(sea)
                .child(name),
        )
    };
    assert_eq!(rules_of(behind), []);
    let card = || {
        let card = row()
            .gap(12.0)
            .on_tap(|| {})
            .child(sea())
            .child(text("Praia do Bonete"));
        page().child(card)
    };
    assert_eq!(rules_of(card), []);
}

#[test]
fn a_card_with_round_corners_needs_a_margin_and_a_row_of_a_list_does_not() {
    let card = |margin: f32| {
        move || {
            let card = row()
                .padding(16.0)
                .radius(12.0)
                .background(Rgba::hex(0xdde6e3));
            let card = card.on_tap(|| {}).child(text("Santos"));
            let around = move || safe_area() + Insets::horizontal(margin);
            column().fill().padding_edges(around).child(card)
        }
    };
    assert_eq!(rules_of(card(0.0)), [Rule::NoMargin]);
    assert_eq!(rules_of(card(16.0)), []);
    let row = || {
        let rows = ["Santos", "Paraty"].map(|name| list_row(name).chevron().on_tap(|| {}));
        column().fill().child(nav_bar("Harbors")).children(rows)
    };
    assert_eq!(rules_of(row), []);
}

fn boat(number: usize) -> Element {
    let edit = row()
        .size(48.0, 48.0)
        .center()
        .on_tap(|| {})
        .child(icon(STAR));
    let edit = edit.accessibility_label(format!("Edit {number}"));
    let name = text(format!("Boat {number}")).flex(1.0);
    row().gap(8.0).child(name).child(edit)
}

fn boats(count: usize) -> Element {
    let add = row().size(56.0, 56.0).center().radius(28.0).on_tap(|| {});
    let add = add.background(Rgba::hex(0xdde6e3)).child(icon(STAR));
    let add = add
        .accessibility_label("Add")
        .absolute()
        .right(12.0)
        .bottom(36.0);
    let around = || safe_area() + Insets::horizontal(16.0);
    let boats = scroll()
        .fill()
        .padding_edges(around)
        .children((0..count).map(boat));
    column().fill().child(boats).child(add)
}

#[test]
fn a_round_button_over_the_end_of_a_list_covers_what_cannot_be_scrolled_away() {
    let mut app = shown(|| boats(40));
    assert_eq!(look(&mut app), []);
    for _ in 0..6 {
        app.drag([100.0, 700.0], [100.0, 100.0], 0.05);
    }
    app.settle();
    let findings = look(&mut app);
    assert_eq!(findings.len(), 1, "{findings:?}");
    let problem = &findings[0].problem;
    assert!(problem.starts_with("this is over “Edit 39”"), "{problem}");
    assert_eq!(rules_of(|| boats(5)), []);
}

#[test]
fn a_page_on_its_side_keeps_clear_of_the_left_and_the_right() {
    let titled = |is_clear: bool| {
        move || {
            let room = move || {
                if is_clear {
                    safe_area()
                } else {
                    Insets::all(16.0)
                }
            };
            column()
                .fill()
                .padding_edges(room)
                .child(text("Harbors"))
                .child(text("Four of them"))
        }
    };
    let on_its_side = |is_clear: bool| {
        let mut app = shown(titled(is_clear));
        Phone::OnItsSide.give_to(&mut app);
        look(&mut app)
    };
    let findings = on_its_side(false);
    assert_eq!(findings.len(), 2, "{findings:?}");
    let problem = &findings[0].problem;
    assert!(
        problem.starts_with("“Harbors” is under what a phone on its side has there"),
        "{problem}"
    );
    assert_eq!(on_its_side(true), []);
}

#[test]
fn the_handle_of_a_row_needs_no_name_of_its_own() {
    let boats = || {
        let boat = |at: Signal<usize>| {
            let handle = row()
                .size(44.0, 44.0)
                .center()
                .child(icon(STAR))
                .reorder_handle();
            let name = text(move || format!("Boat {}", at.get())).flex(1.0);
            row().center().padding(16.0).child(name).child(handle)
        };
        let boats = list(|| 5, 76.0, boat).keys(|at| at).reorderable(|_, _| {});
        column()
            .fill()
            .padding_edges(safe_area)
            .child(boats.flex(1.0))
    };
    assert_eq!(rules_of(boats), []);
}
