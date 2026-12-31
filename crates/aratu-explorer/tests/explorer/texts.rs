//! What `look` says of texts.

use aratu_explorer::{Phone, Rule, look};
use aratu_ui::canvas::{Canvas, Path, canvas};
use aratu_ui::{
    Config, Element, Gradient, Headless, HitTest, Insets, Justify, Rgba, Role, Stack, column,
    horizontal_scroll, icon, image, images, light_dark, rich, row, run, safe_area, scroll, signal,
    span, stack, text, text_area, text_input,
};

use crate::{STAR, page, rules_of, shown};

const LONG: &str = "Bring the mask, the snorkel, the big thermos and a towel for each of us";

fn rules_on(phone: Phone, build: impl FnOnce() -> Element + 'static) -> Vec<Rule> {
    let mut app = shown(build);
    phone.give_to(&mut app);
    app.settle();
    let findings = look(&mut app);
    findings.iter().map(|finding| finding.rule).collect()
}

#[test]
fn a_finding_says_what_is_wrong_where_and_what_to_do() {
    let mut app = shown(|| page().child(row().child(text(LONG).shrink(0.0).width(500.0))));
    let findings = look(&mut app);
    let [finding] = &findings[..] else {
        panic!("{findings:?}");
    };
    let told = finding.to_string();
    let lines: Vec<&str> = told.lines().collect();
    assert!(
        lines[0].starts_with("“Bring the mask, the snorkel, the big th…” goes "),
        "{told}"
    );
    assert!(
        lines[0].ends_with(" points past the right edge of the window [CutText]"),
        "{told}"
    );
    assert!(lines[1].starts_with("  --> "), "{told}");
    assert!(lines[1].contains("tests/explorer/texts.rs:"), "{told}");
    assert!(lines[3].contains("text(LONG).shrink(0.0)"), "{told}");
    assert!(lines[4].trim_end().ends_with("^^^^"), "{told}");
    assert!(lines[5].starts_with("  = help: let it wrap"), "{told}");
}

#[test]
fn a_text_with_too_little_height_is_cut() {
    let fixed = || page().child(row().height(30.0).clip().child(text(LONG).flex(1.0)));
    assert_eq!(rules_of(fixed), [Rule::CutText]);
    let enough = || page().child(row().min_height(30.0).clip().child(text(LONG).flex(1.0)));
    assert_eq!(rules_of(enough), []);
}

#[test]
fn a_text_that_runs_out_of_its_box_is_cut() {
    let chip = |width: f32| {
        let chip = row()
            .width(width)
            .radius(8.0)
            .background(Rgba::hex(0xdde6e3));
        page().child(chip.center().child(text("Umbrellas").shrink(0.0)))
    };
    assert_eq!(rules_of(move || chip(50.0)), [Rule::CutText]);
    assert_eq!(rules_of(move || chip(100.0)), []);
}

#[test]
fn a_number_that_outgrows_the_ring_around_it_is_cut() {
    let ring = |most: f32| {
        move || {
            let circle = Path::circle([60.0, 60.0], 60.0);
            let pale = Rgba::hex(0xdde6e3);
            let drawing = canvas(move |canvas: &mut Canvas| canvas.fill(&circle, pale));
            let drawing = drawing.absolute().inset(0.0).accessibility_hidden();
            let number = text("100%").font_size(30.0).max_text_scale(most);
            let ring = row().size(120.0, 120.0).center();
            page().child(ring.child(drawing).child(number))
        }
    };
    assert_eq!(rules_of(ring(3.0)), []);
    let on_a_small_one = |most| rules_on(Phone::SmallWithLargeText, ring(most));
    assert_eq!(on_a_small_one(3.0), [Rule::CutText]);
    assert_eq!(on_a_small_one(1.2), []);
}

#[test]
fn a_label_that_ends_in_an_ellipsis_is_cut() {
    let narrow = |width: f32| {
        let button = row()
            .width(width)
            .height(48.0)
            .on_tap(|| {})
            .accessibility_role(Role::Button);
        page().child(button.child(text("Add to the list").max_lines(1).flex(1.0)))
    };
    assert_eq!(rules_of(move || narrow(80.0)), [Rule::CutText]);
    assert_eq!(rules_of(move || narrow(160.0)), []);
}

#[test]
fn the_end_of_a_long_name_in_a_row_may_be_left_out() {
    let named = || {
        let row = row()
            .height(48.0)
            .on_tap(|| {})
            .accessibility_role(Role::Button);
        page().child(row.child(text(LONG).max_lines(1).flex(1.0)))
    };
    assert_eq!(rules_of(named), []);
}

#[test]
fn a_word_broken_in_the_middle_is_cut() {
    let narrow = |width: f32| page().child(row().width(width).child(text("Finished").flex(1.0)));
    assert_eq!(rules_of(move || narrow(40.0)), [Rule::CutText]);
    assert_eq!(rules_of(move || narrow(90.0)), []);
}

#[test]
fn a_number_is_whole_whatever_the_size_of_its_letters() {
    let weather = |words: &'static str| {
        move || {
            let degrees = text(words).font_size(40.0).flex(1.0);
            let beside = row().width(90.0).child(degrees);
            page().child(beside)
        }
    };
    let on = |phone: Phone, words| rules_on(phone, weather(words));
    assert_eq!(on(Phone::SmallWithLargeText, "27.5°"), [Rule::CutText]);
    assert_eq!(on(Phone::Usual, "27.5°C"), [Rule::CutText]);
    assert_eq!(on(Phone::Usual, "27 28"), []);
    assert_eq!(on(Phone::Usual, "26–27"), []);
}

#[test]
fn a_hint_has_to_fit_unless_the_user_made_the_letters_large() {
    let search = |width: f32| {
        move || {
            let field = text_input(signal(String::new())).font_size(17.0);
            let field = field.placeholder("Find a book by its title or by who wrote it");
            page().child(field.size(width, 44.0))
        }
    };
    assert_eq!(rules_on(Phone::Usual, search(200.0)), [Rule::CutText]);
    assert_eq!(rules_on(Phone::Usual, search(350.0)), []);
    assert_eq!(rules_on(Phone::LargeText, search(350.0)), []);
}

#[test]
fn a_number_that_is_written_in_a_field_goes_on_in_the_next_line() {
    let note = || {
        let words = signal(String::from("2147483647"));
        let note = text_area(words).font_size(40.0).width(150.0);
        page().child(note.accessibility_label("Note"))
    };
    assert_eq!(rules_of(note), []);
}

#[test]
fn a_text_that_scrolls_is_not_cut() {
    let long = || {
        let lines = (0..60).map(|line| text(format!("Line {line}")).line_height(23.0));
        scroll()
            .fill()
            .background(Rgba::hex(0xf5f7f6))
            .padding_edges(|| safe_area() + Insets::all(16.0))
            .children(lines)
    };
    assert_eq!(rules_of(long), []);
}

#[test]
fn cards_that_go_on_past_the_edge_of_a_carousel_are_not_cut() {
    let card = |name| {
        let card = column()
            .size(200.0, 120.0)
            .shrink(0.0)
            .padding(12.0)
            .radius(12.0);
        card.background(Rgba::hex(0xdde6e3)).child(text(name))
    };
    let carousel = move || {
        let cards = [
            "Santos",
            "Ilhabela and its beaches",
            "Paraty",
            "Angra dos Reis",
        ]
        .map(card);
        let cards = horizontal_scroll().gap(12.0).padding(16.0).children(cards);
        column().fill().padding_edges(safe_area).child(cards)
    };
    assert_eq!(rules_of(carousel), []);
}

#[test]
fn two_texts_in_one_place_overlap() {
    let price = |left: f32| {
        let price = text("12,50").absolute().left(left).top(0.0);
        page().child(row().height(24.0).child(text("Umbrella")).child(price))
    };
    assert_eq!(rules_of(move || price(20.0)), [Rule::Overlap]);
    assert_eq!(rules_of(move || price(120.0)), []);
}

#[test]
fn a_picture_that_is_zoomed_can_be_moved_away_from_under_a_hint() {
    let mut app = shown(|| {
        let legend = text("A line every metre").font_size(20.0);
        let map = column().flex(1.0).center().child(legend);
        let hint = text("Pinch to come nearer")
            .absolute()
            .top(370.0)
            .left(120.0);
        let page = column().fill().background(Rgba::WHITE);
        page.child(map.zoomable(6.0)).child(hint)
    });
    app.pinch([195.0, 422.0], [40.0, 240.0], 0.0, 0.3);
    app.settle();
    assert_eq!(look(&mut app), []);
}

#[test]
fn a_badge_over_the_corner_of_an_icon_is_fine() {
    let badge = || {
        let count = row()
            .absolute()
            .right(-4.0)
            .top(-4.0)
            .size(16.0, 16.0)
            .center()
            .radius(8.0);
        let count = count.background(Rgba::hex(0xb5342a));
        let count = count.child(text("3").font_size(11.0).color(Rgba::WHITE));
        let bell = row()
            .size(48.0, 48.0)
            .center()
            .child(icon(STAR).font_size(28.0));
        let bell = bell.on_tap(|| {}).accessibility_label("3 messages");
        page().child(row().child(bell.child(count)))
    };
    assert_eq!(rules_of(badge), []);
}

#[test]
fn a_line_through_a_text_is_not_another_text() {
    let done = || page().child(rich(vec![span("Charge the camera").strike()]));
    assert_eq!(rules_of(done), []);
}

#[test]
fn a_text_behind_an_opaque_box_is_not_overlapped() {
    let menu = || {
        let menu = column().absolute().left(100.0).top(0.0).size(200.0, 60.0);
        let menu = menu.padding(12.0).background(Rgba::WHITE);
        let menu = menu.child(text("Delete this one"));
        page().child(column().height(80.0).child(text(LONG)).child(menu))
    };
    assert_eq!(rules_of(menu), []);
}

#[test]
fn a_color_that_is_too_close_to_the_one_behind_it_is_hard_to_read() {
    let pale = |color: u32| move || page().child(text("Low tide at 6:40").color(Rgba::hex(color)));
    assert_eq!(rules_of(pale(0xd0d7de)), [Rule::UnreadableText]);
    assert_eq!(rules_of(pale(0x57606a)), []);
}

#[test]
fn a_color_that_was_made_for_light_mode_is_hard_to_read_in_dark_mode() {
    const DAY: Rgba = Rgba::hex(0x1f2933);
    const NIGHT: Rgba = Rgba::hex(0xe5e9ec);
    let found_in_the_dark = |follows: bool| {
        let config = Config {
            dark_background: Some(Rgba::hex(0x10151a)),
            ..Config::default()
        };
        let tide = move || {
            let tide = text("Low tide at 6:40");
            page().child(if follows {
                tide.color(light_dark(DAY, NIGHT))
            } else {
                tide.color(DAY)
            })
        };
        let mut app = Headless::launch(move || run(config, tide));
        assert_eq!(look(&mut app), [], "it was made for light mode");
        Phone::Dark.give_to(&mut app);
        look(&mut app)
    };
    let findings = found_in_the_dark(false);
    assert_eq!(findings.len(), 1, "{findings:?}");
    let problem = &findings[0].problem;
    assert!(problem.contains("#1f2933 on #10151a"), "{problem}");
    assert_eq!(found_in_the_dark(true), []);
}

#[test]
fn a_text_on_a_picture_is_judged_with_the_colors_of_the_picture() {
    let caption = |color: u32| {
        move || {
            let sand = image(images::blank([60, 40], Rgba::hex(color)));
            let sand = sand.accessibility_label("A beach").absolute().inset(0.0);
            let name = text("Praia do Bonete").color(Rgba::WHITE).relative();
            page().child(column().height(120.0).padding(12.0).child(sand).child(name))
        }
    };
    assert_eq!(rules_of(caption(0xf1e9d2)), [Rule::UnreadableText]);
    assert_eq!(rules_of(caption(0x1d4e57)), []);
}

#[test]
fn letters_that_nobody_sees_are_not_judged() {
    let busy = || {
        let label = text("Save").color(Rgba::TRANSPARENT);
        let arc = icon(STAR).absolute().left(16.0).top(12.0);
        let button = row().height(48.0).padding(12.0).on_tap(|| {}).child(label);
        page().child(button.accessibility_label("Saving").child(arc))
    };
    assert_eq!(rules_of(busy), []);
}

#[test]
fn bold_letters_and_their_edges_are_not_what_is_behind_them() {
    let initials = || {
        let letters = text("FS").font_size(16.0).bold().color(Rgba::WHITE);
        let circle = row().size(44.0, 44.0).center().radius(22.0);
        page().child(row().child(circle.background(Rgba::hex(0xc66d06)).child(letters)))
    };
    assert_eq!(rules_of(initials), []);
}

#[test]
fn a_letter_at_the_edge_of_what_scrolls_is_not_judged_by_a_part_of_it() {
    let code = || {
        let words = [
            span("let next = "),
            span("today").color(Rgba::hex(0x1d4ed8)),
        ];
        let line = rich(words).max_lines(1);
        let line = horizontal_scroll().width(76.0).child(line);
        page().child(row().child(line))
    };
    assert_eq!(rules_of(code), []);
}

#[test]
fn what_is_done_may_be_pale_and_struck_through() {
    let task = || {
        let pale = Rgba::hex(0x94a3b8);
        let words = rich(vec![span(LONG).strike()]).color(pale).flex(1.0);
        let check = icon(STAR).color(Rgba::hex(0x0d9488));
        let task = row().gap(12.0).padding(14.0).on_tap(|| {});
        let task = task.accessibility_role(Role::Button);
        page().child(task.accessibility_checked(true).child(check).child(words))
    };
    assert_eq!(rules_of(task), []);
}

#[test]
fn what_cannot_be_tapped_now_may_be_pale() {
    let off = || {
        let label = text("Send").color(Rgba::hex(0xc3cad1));
        let button = row()
            .height(48.0)
            .on_tap(|| {})
            .accessibility_role(Role::Button);
        page().child(button.accessibility_disabled(true).child(label))
    };
    assert_eq!(rules_of(off), []);
}

#[test]
fn what_is_told_to_be_off_may_be_pale_though_it_is_no_button() {
    let day = |is_off: bool| {
        move || {
            let number = text("16").color(Rgba::hex(0xc3cad1));
            let day = row()
                .size(44.0, 44.0)
                .center()
                .accessibility_label("16 January");
            page().child(row().child(day.accessibility_disabled(is_off).child(number)))
        }
    };
    assert_eq!(rules_of(day(true)), []);
    assert_eq!(rules_of(day(false)), [Rule::UnreadableText]);
}

#[test]
fn a_text_that_runs_out_of_a_low_box_is_over_the_next_one() {
    let page_of = |height: Option<f32>| {
        move || {
            let name = text("Santos at dawn").font_size(28.0);
            let name = match height {
                Some(height) => name.height(height),
                None => name,
            };
            let words = text("Seen from the pier, with the fishermen").font_size(20.0);
            page().child(name).child(words)
        }
    };
    assert_eq!(rules_of(page_of(Some(8.0))), [Rule::Overlap]);
    assert_eq!(rules_of(page_of(None)), []);
}

#[test]
fn a_text_that_touches_the_edge_of_the_window_has_no_margin() {
    let list = |margin: f32| {
        move || {
            let around = move || safe_area() + Insets::horizontal(margin);
            column().fill().padding_edges(around).child(text(LONG))
        }
    };
    assert_eq!(rules_of(list(0.0)), [Rule::NoMargin]);
    assert_eq!(rules_of(list(16.0)), []);
    let screens = move || stack(Stack::new(()), move |()| list(0.0)());
    assert_eq!(rules_of(screens), [Rule::NoMargin], "a swipe goes back");
}

#[test]
fn a_text_under_a_fade_is_not_taken_for_a_part_of_the_one_over_it() {
    let row = || {
        let fade = Gradient::new([(0.0, Rgba::WHITE.with_opacity(0.0)), (1.0, Rgba::WHITE)]);
        let fade = column()
            .absolute()
            .inset(0.0)
            .gradient(fade)
            .hit_test(HitTest::Listeners);
        let texts = column()
            .width(200.0)
            .child(text(LONG).max_lines(2))
            .child(text("2147483647"));
        page().child(column().height(90.0).child(texts).child(fade))
    };
    assert_eq!(rules_of(row), []);
}

#[test]
fn a_letter_that_only_decorates_a_card_may_be_pale() {
    let card = |title: &'static str, is_hidden: bool| {
        move || {
            let letter = text("P").color(Rgba::hex(0xe4cabb));
            let letter = if is_hidden {
                letter.accessibility_hidden()
            } else {
                letter
            };
            let card = row().padding(16.0).gap(16.0).on_tap(|| {});
            page().child(card.child(letter).child(text(title)))
        }
    };
    assert_eq!(rules_of(card("Paraty", true)), []);
    assert_eq!(rules_of(card("P", true)), []);
    assert_eq!(rules_of(card("Paraty", false)), [Rule::UnreadableText]);
}

#[test]
fn a_text_that_touches_the_border_of_its_card_has_no_margin() {
    let card = |padding: f32, color: u32| {
        move || {
            let card = column()
                .padding(padding)
                .radius(12.0)
                .background(Rgba::hex(color));
            page().child(card.child(text("Santos")).child(text("Low tide at 6:40")))
        }
    };
    assert_eq!(
        rules_of(card(0.0, 0xdde6e3)),
        [Rule::NoMargin, Rule::NoMargin]
    );
    assert_eq!(rules_of(card(12.0, 0xdde6e3)), []);
    assert_eq!(rules_of(card(0.0, 0xffffff)), []);
}

#[test]
fn a_text_with_a_color_behind_it_is_its_own_box() {
    let marked = || page().child(row().child(text("New").background(Rgba::hex(0xffe08a))));
    assert_eq!(rules_of(marked), []);
}

#[test]
fn a_bubble_keeps_away_from_the_side_that_it_is_on() {
    let message = |margin: f32| {
        move || {
            let bubble = row()
                .padding(12.0)
                .radius(18.0)
                .background(Rgba::hex(0xdde6e3));
            let line = row()
                .justify(Justify::End)
                .child(bubble.child(text("See you there")));
            let line = line.padding_edges(Insets::horizontal(margin));
            column().fill().padding_edges(safe_area).child(line)
        }
    };
    assert_eq!(rules_of(message(0.0)), [Rule::NoMargin]);
    assert_eq!(rules_of(message(12.0)), []);
}

#[test]
fn a_text_from_right_to_left_is_judged_as_any_other() {
    const WORDS: &str = "הביאו את המסכה, את השנורקל, את התרמוס הגדול ומגבת לכל אחד מאיתנו";
    let words = || text(WORDS).flex(1.0);
    let fixed = move || page().child(row().height(30.0).clip().child(words()));
    assert_eq!(rules_of(fixed), [Rule::CutText]);
    let enough = move || page().child(row().min_height(30.0).clip().child(words()));
    assert_eq!(rules_of(enough), []);
    let card = || {
        let card = column()
            .padding(12.0)
            .radius(12.0)
            .background(Rgba::hex(0xdde6e3));
        page().child(card.child(text(WORDS)).child(text(WORDS).max_lines(1)))
    };
    assert_eq!(rules_of(card), []);
}
