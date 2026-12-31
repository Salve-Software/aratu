//! Texts that are cut, or that run out of what they are in.

use aratu_ui::{Inspected, Rect, Role};

use crate::finding::{Finding, Place, Rule};
use crate::screen::{BOTTOM, LEFT, RIGHT, SIDES, Screen, TOP, holds, past};
use crate::snippet;

const SLACK: f32 = 1.5;
const LEAST_CUT_OFF_A_LINE: f32 = 0.2;
const SHORT_TEXT: usize = 24;
const FEW_LETTERS: usize = 6;
const LEAST_PART_TOLD: f32 = 0.6;
const LONGEST_WORD: usize = 16;
const LONGEST_WORD_ENLARGED: usize = 7;
const LONGEST_NUMBER: usize = 12;
const LEAST_WIDTH_ENLARGED: f32 = 360.0;
const FIRST_LETTER_OF_OTHER_SCRIPTS: char = '\u{250}';

const GROWS: &str = "give what is around it a `min_height` in place of a `height`, so that it grows \
                     with the text";
const WRAPS: &str = "let it wrap: a text beside others needs `.flex(1.0)`, and nothing around it may \
                     be wider than the window";
const OUTGROWS: &str = "have the drawing grow with `text_scale()`, or keep the text in it with \
                        `.max_text_scale(1.3)`";

pub(crate) fn judge(screen: &Screen, findings: &mut Vec<Finding>) {
    for (at, text, _) in screen.texts() {
        let found = cut_off(screen, at, text)
            .or_else(|| out_of_its_box(screen, at, text))
            .or_else(|| shortened(screen, at, text))
            .or_else(|| broken(screen, at, text))
            .or_else(|| broken_number(screen, at, text));
        findings.extend(found);
    }
}

fn length_along(rect: Rect, side: usize) -> f32 {
    [rect.w, rect.h][side % 2]
}

fn is_cut_off(ink: Rect, side: usize, by: f32) -> bool {
    let is_across = side == LEFT || side == RIGHT;
    by > SLACK && (is_across || by > length_along(ink, side) * LEAST_CUT_OFF_A_LINE)
}

fn cut_off(screen: &Screen, at: usize, text: &Inspected) -> Option<Finding> {
    let window = screen.window;
    let area = text
        .clip
        .map_or(Some(window), |clip| clip.intersection(window))?;
    let mut worst: Option<(usize, f32, Rect)> = None;
    for line in &text.looks.lines {
        let hidden = past(area, line.ink).into_iter().enumerate();
        for (side, by) in hidden.filter(|(side, by)| is_cut_off(line.ink, *side, *by)) {
            let is_worst = worst.is_none_or(|(_, most, _)| by > most);
            if is_worst && screen.travel(at, side) < 1.0 {
                worst = Some((side, by, line.ink));
            }
        }
    }
    let (side, by, ink) = worst?;
    let is_by_window = past(window, area)[side].abs() < 1.0;
    let is_down = side == TOP || side == BOTTOM;
    let name = screen.name(at);
    let side = SIDES[side];
    let (rule, problem, help) = match (is_by_window, is_down) {
        (true, true) => (
            Rule::OutOfReach,
            format!("{name} goes past the {side} of the window, and nothing scrolls to it"),
            "put what is longer than the window in a `scroll`, as each `page` does",
        ),
        (true, false) => (
            Rule::CutText,
            format!("{name} goes {by:.0} points past the {side} edge of the window"),
            WRAPS,
        ),
        (false, true) => (
            Rule::CutText,
            format!("{name} is cut at its {side} by what it is in"),
            GROWS,
        ),
        (false, false) => (
            Rule::CutText,
            format!("{name} is cut at its {side} by what it is in"),
            WRAPS,
        ),
    };
    Some(screen.finding(rule, (at, ink), problem, help))
}

fn is_drawing(screen: &Screen, at: usize) -> bool {
    let element = &screen.elements[at];
    let is_under =
        |inner: &Inspected| inner.kind == "canvas" && holds(inner.frame, element.frame, SLACK);
    let mut inside = screen.children(at).map(|inner| &screen.elements[inner]);
    is_under(element) || inside.any(is_under)
}

// Of what is laid out in it. A label over the border of its card is there on purpose, and what scrolls or
// zooms is longer than its box.
fn out_of_its_box(screen: &Screen, at: usize, text: &Inspected) -> Option<Finding> {
    let mut outward = screen.outward(at);
    let mut in_flow = outward.by_ref().take_while(|around| {
        let element = &screen.elements[*around];
        let is_laid_out = element.looks.is_box || !element.is_absolute;
        is_laid_out && !screen.scrolls_or_zooms(*around)
    });
    let is_box = |around: usize| screen.elements[around].looks.is_box;
    let around = in_flow.find(|around| is_box(*around) || is_drawing(screen, *around))?;
    let edge = screen.elements[around].frame;
    let lines = text.looks.lines.iter();
    let inside = lines.filter(|line| edge.intersection(line.ink).is_some());
    let sides = inside.flat_map(|line| {
        let sides = past(edge, line.ink).into_iter().enumerate();
        sides.map(move |(side, by)| (side, by, line.ink))
    });
    let others = sides.filter(|(side, ..)| *side != TOP);
    let (side, by, ink) = others.max_by(|one, other| one.1.total_cmp(&other.1))?;
    let help = if !is_box(around) {
        OUTGROWS
    } else if side == BOTTOM {
        "give the box a `min_height` in place of a `height`, so that it grows with the text"
    } else {
        "give the box more room, or let the text wrap with `.flex(1.0)`"
    };
    let name = screen.name(at);
    let side = SIDES[side];
    let problem = format!("{name} goes {by:.0} points past the {side} of the box that it is in");
    (by > SLACK).then(|| screen.finding(Rule::CutText, (at, ink), problem, help))
}

fn count_letters(text: &str) -> usize {
    text.chars().filter(|it| !it.is_whitespace()).count()
}

fn is_in_field(screen: &Screen, at: usize) -> bool {
    let control = screen.control_around(at);
    control.is_some_and(|(_, access)| access.role == Role::TextField)
}

// The end of a long name may be left out. What the code itself says, or the few words of a button, has
// to be whole, and so does the hint of a field in letters of the usual size.
fn may_be_shortened(screen: &Screen, at: usize, text: &Inspected, shown: usize) -> bool {
    if is_in_field(screen, at) {
        return screen.is_enlarged;
    }
    let whole = count_letters(&text.text);
    let is_label = screen
        .control_around(at)
        .is_some_and(|(_, access)| access.label == text.text);
    let is_enough = shown >= FEW_LETTERS && shown as f32 >= whole as f32 * LEAST_PART_TOLD;
    let is_long = whole > SHORT_TEXT && shown >= FEW_LETTERS;
    let is_fine = is_long || is_enough && !is_label;
    let is_of_code = || {
        let place = screen.source(at).map(Place::from);
        place.is_some_and(|place| snippet::line_has(&place, &text.text))
    };
    is_fine && (screen.is_enlarged || !is_of_code())
}

fn shortened(screen: &Screen, at: usize, text: &Inspected) -> Option<Finding> {
    let shown = count_letters(&text.text[..text.cut_at?]);
    if may_be_shortened(screen, at, text, shown) {
        return None;
    }
    let whole = count_letters(&text.text);
    let name = screen.name(at);
    let help = if is_in_field(screen, at) {
        "say less in the hint, or give the field more room"
    } else {
        "give it more room, or more lines with `max_lines`, or fewer words"
    };
    Some(screen.finding(
        Rule::CutText,
        (at, text.frame),
        format!("only {shown} of the {whole} letters of {name} are seen"),
        help,
    ))
}

fn around_starts_of_lines(text: &Inspected) -> impl Iterator<Item = (&str, &str)> {
    let starts = text.looks.lines.iter().map(|line| line.start);
    let starts = starts.filter(|start| *start > 0);
    starts.filter_map(|start| text.text.split_at_checked(start))
}

fn broken_number(screen: &Screen, at: usize, text: &Inspected) -> Option<Finding> {
    let is_between = |letter: char| letter.is_whitespace() || "–—-/".contains(letter);
    let has_digit = |part: &str| part.contains(|letter: char| letter.is_ascii_digit());
    if is_in_field(screen, at) {
        return None;
    }
    let number = around_starts_of_lines(text).find_map(|(before, after)| {
        let head = before.rsplit(is_between).next()?;
        let tail = after.split(is_between).next()?;
        let is_split = !head.is_empty() && !tail.is_empty();
        let is_number = has_digit(head) || has_digit(tail);
        let is_short = head.chars().count() + tail.chars().count() <= LONGEST_NUMBER;
        (is_split && is_number && is_short).then(|| format!("{head}{tail}"))
    })?;
    Some(screen.finding(
        Rule::CutText,
        (at, text.frame),
        format!("the number “{number}” is broken in two, as there is no room for it"),
        "put it below what is beside it with `.wrap()` on the `row`, and keep it whole with \
         `.shrink(0.0)`",
    ))
}

fn broken(screen: &Screen, at: usize, text: &Inspected) -> Option<Finding> {
    if screen.is_enlarged && screen.window.w < LEAST_WIDTH_ENLARGED {
        return None;
    }
    let longest = if screen.is_enlarged {
        LONGEST_WORD_ENLARGED
    } else {
        LONGEST_WORD
    };
    let is_of_word =
        |letter: char| letter.is_alphabetic() && letter < FIRST_LETTER_OF_OTHER_SCRIPTS;
    let word = around_starts_of_lines(text).find_map(|(before, after)| {
        let head = before.rsplit(|letter| !is_of_word(letter)).next()?;
        let tail = after.split(|letter| !is_of_word(letter)).next()?;
        let is_split = !head.is_empty() && !tail.is_empty();
        let is_short = head.chars().count() + tail.chars().count() <= longest;
        (is_split && is_short).then(|| format!("{head}{tail}"))
    })?;
    Some(screen.finding(
        Rule::CutText,
        (at, text.frame),
        format!("the word “{word}” is broken in two, as there is no room for it"),
        "give the text more room, or keep it in one line with `.max_lines(1)`",
    ))
}
