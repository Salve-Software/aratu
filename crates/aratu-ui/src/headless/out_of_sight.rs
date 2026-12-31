//! Scrolling with a finger to what is out of sight, and what a test hears of an element that is.

use std::cmp::Reverse;

use aratu_scene::Rect;
use aratu_shell::{Access, Role};

use super::{FRAME_SECONDS, Headless};
use crate::host::access;
use crate::host::gestures::drags::{SLOP, VELOCITY_WINDOW};
use crate::host::nodes::NodeRef;
use crate::host::way_to_show::{
    WayToShow, scroll_area, scroller_with_id, way_on, way_to_show, would_drag,
};
use crate::net::server;

const MOST_DRAGS: usize = 1_000;
const DRAG_SECONDS: f32 = 0.05;
const LONGEST_COAST_FRAMES: usize = 240;
const LEAST_PROGRESS: f64 = 0.5;

// How much of the view a drag goes through, and where: along the way and across it.
const GRIPS: [[f32; 3]; 8] = [
    [0.8, 0.5, 0.5],
    [0.8, 0.5, 0.05],
    [0.8, 0.5, 0.95],
    [0.3, 1.0, 0.5],
    [0.3, 0.0, 0.5],
    [0.3, 1.0, 0.05],
    [0.3, 0.0, 0.05],
    [0.3, 1.0, 0.95],
];

struct FingerPath {
    from: [f32; 2],
    past_slop: [f32; 2],
    by: [f32; 2],
}

impl FingerPath {
    fn within(open: Rect, by: [f32; 2], [part, along, across]: [f32; 3]) -> Self {
        let sides = [(open.x, open.w), (open.y, open.h)];
        let by = [0, 1].map(|axis| {
            let most = sides[axis].1 * part;
            by[axis].clamp(-most, most)
        });
        let from = [0, 1].map(|axis| {
            let (start, length) = sides[axis];
            let at = if by[axis] == 0.0 { across } else { along };
            start + (length - by[axis].abs()) * at + by[axis].max(0.0)
        });
        let slop = (SLOP + 1.0) / by[0].abs().max(by[1].abs());
        Self {
            from,
            past_slop: [0, 1].map(|axis| from[axis] - by[axis] * slop),
            by,
        }
    }

    fn end(&self) -> [f32; 2] {
        [0, 1].map(|axis| self.past_slop[axis] - self.by[axis])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Part,
    Words,
    Whole,
}

fn fit(text: &str, label: &str) -> Option<Fit> {
    if text == label {
        return Some(Fit::Whole);
    }
    let ends = |letter: Option<char>| letter.is_none_or(|letter| !letter.is_alphanumeric());
    let mut places = text.match_indices(label);
    let are_words = places.any(|(at, _)| {
        let (before, after) = (&text[..at], &text[at + label.len()..]);
        ends(before.chars().next_back()) && ends(after.chars().next())
    });
    let is_part = || text.contains(label).then_some(Fit::Part);
    are_words.then_some(Fit::Words).or_else(is_part)
}

fn find_anywhere(label: &str) -> Option<Access> {
    let is_it = |text: &str| fit(text, label) >= Some(Fit::Words);
    access::elements_anywhere().into_iter().find(|element| {
        element.role != Role::Scroll && (is_it(&element.label) || is_it(&element.hint))
    })
}

fn distance_in_words([across, down]: [f32; 2]) -> String {
    let (points, to) = match (down.abs() >= across.abs(), down > 0.0, across > 0.0) {
        (true, true, _) => (down, "further down"),
        (true, false, _) => (down, "further up"),
        (false, _, true) => (across, "further to the right"),
        (false, _, false) => (across, "further to the left"),
    };
    format!("{:.0} points {to}", points.abs())
}

impl Headless {
    /// Scrolls with a finger until the element with this label is in sight, as `tap` does by itself.
    /// It goes through a list to its end and back to find a row that is not made yet.
    #[track_caller]
    pub fn scroll_to(&mut self, label: &str) {
        let mut target = self.search(label);
        for _ in 0..MOST_DRAGS {
            let Some(way) = way_to_show(target.id) else {
                self.place_to_touch(label, self.found(label).frame);
                return;
            };
            if !self.drag_content(way) {
                let is_locked = scroll_area(way.scroller).is_some_and(|area| area.is_locked);
                let why = if is_locked {
                    "it is locked"
                } else {
                    "something in it or over it takes the drag"
                };
                let there = distance_in_words(way.by);
                panic!(
                    "{label:?} is out of sight, {there}, and a finger does not scroll there: {why}"
                );
            }
            let Some((_, found)) = self.nearest(label) else {
                panic!("{label:?} went away as a finger scrolled to it");
            };
            target = found;
        }
        panic!("{label:?} is still out of sight after {MOST_DRAGS} drags");
    }

    #[track_caller]
    pub(super) fn bring_in_sight(&mut self, label: &str) {
        let found = self.find(label);
        if found
            .as_ref()
            .is_some_and(|found| self.is_touchable(found.frame))
        {
            return;
        }
        let hidden = found.or_else(|| find_anywhere(label));
        if hidden.is_some_and(|element| way_to_show(element.id).is_some()) {
            self.scroll_to(label);
        }
    }

    // The one that fits best, and the first of those in sight if several do.
    fn nearest(&self, label: &str) -> Option<(Fit, Access)> {
        let anywhere = access::elements_anywhere().into_iter();
        let all = self.elements().into_iter().chain(anywhere);
        let labeled = all.filter(|element| element.role != Role::Scroll);
        let fits = labeled.filter_map(|element| {
            let fit = fit(&element.label, label).max(fit(&element.hint, label));
            Some((fit?, element))
        });
        fits.enumerate()
            .max_by_key(|(at, (fit, _))| (*fit, Reverse(*at)))
            .map(|(_, found)| found)
    }

    #[track_caller]
    fn search(&mut self, label: &str) -> Access {
        let is_clear = |found: &(Fit, Access)| found.0 >= Fit::Words;
        if let Some((_, found)) = self.nearest(label).filter(is_clear) {
            return found;
        }
        let _is_at_rest = self.try_to_rest(server::has_unanswered).is_ok();
        let all = self.elements().into_iter();
        let scrollers = all.filter(|element| element.role == Role::Scroll);
        let scrollers: Vec<u64> = scrollers.map(|scroller| scroller.id).collect();
        let mut drags = 0;
        for (scroller, on) in scrollers.iter().flat_map(|it| [(*it, true), (*it, false)]) {
            while drags < MOST_DRAGS && self.turn_page_that_comes(scroller, on) {
                drags += 1;
                if let Some((_, found)) = self.nearest(label).filter(is_clear) {
                    return found;
                }
            }
        }
        let limit = if drags < MOST_DRAGS {
            "to its ends".into()
        } else {
            format!("for {MOST_DRAGS} drags")
        };
        match self.nearest(label) {
            Some((_, found)) => found,
            None => panic!(
                "no {label:?} among {:?}, nor in what scrolls, which was gone through {limit}",
                self.read()
            ),
        }
    }

    fn turn_page_that_comes(&mut self, scroller: u64, on: bool) -> bool {
        self.turn_page(scroller, on) || {
            let _is_at_rest = self.try_to_rest(server::has_unanswered).is_ok();
            self.turn_page(scroller, on)
        }
    }

    fn turn_page(&mut self, scroller: u64, on: bool) -> bool {
        let mut elements = self.elements().into_iter();
        let scroll = elements.find(|element| element.id == scroller);
        let Some(scroll) = scroll.and_then(|element| element.scroll) else {
            return false;
        };
        let room = if on {
            scroll.extent - scroll.scrolled
        } else {
            -scroll.scrolled
        };
        let by = if scroll.horizontal {
            [room as f32, 0.0]
        } else {
            [0.0, room as f32]
        };
        let way = way_on(scroller_with_id(scroller), by);
        room.abs() >= LEAST_PROGRESS && self.drag_content(way)
    }

    fn drag_content(&mut self, way: WayToShow) -> bool {
        GRIPS.into_iter().any(|grip| {
            let area = scroll_area(way.scroller).filter(|area| !area.is_locked);
            area.is_some_and(|area| {
                let path = FingerPath::within(area.open, way.by, grip);
                would_drag(&self.scene, way.scroller, path.from, path.by)
                    && self.drag_along(&path, way.scroller, area.scrolled)
            })
        })
    }

    fn drag_along(&mut self, path: &FingerPath, scroller: NodeRef, before: [f64; 2]) -> bool {
        self.press(path.from);
        self.move_finger(path.past_slop, 0.0);
        self.move_finger(path.end(), DRAG_SECONDS);
        self.advance(VELOCITY_WINDOW + 2.0 * FRAME_SECONDS);
        self.lift();
        let _is_at_rest = (0..LONGEST_COAST_FRAMES).any(|_| !self.step(FRAME_SECONDS));
        scroll_area(scroller).is_none_or(|now| {
            let moved = |axis: usize| (now.scrolled[axis] - before[axis]).abs();
            moved(0).max(moved(1)) >= LEAST_PROGRESS
        })
    }

    pub(super) fn why_not_found(&self, label: &str) -> String {
        if let Some(element) = find_anywhere(label) {
            let there = way_to_show(element.id).map(|way| distance_in_words(way.by));
            return match there {
                Some(there) => format!(
                    "{label:?} is out of sight, {there}. A person scrolls there first, as \
                     `app.scroll_to({label:?})` does"
                ),
                None => format!(
                    "{label:?} is out of sight, and nothing scrolls to it: what has more in it than \
                     room for it goes in a `scroll`"
                ),
            };
        }
        let missing = format!("no {label:?} among {:?}", self.read());
        let has_more = |element: &Access| {
            let scroll = element.scroll.filter(|scroll| scroll.rows.is_some());
            scroll.is_some_and(|scroll| scroll.extent > 0.0)
        };
        if self.elements().iter().any(has_more) {
            format!(
                "{missing}. A list makes its rows as they come in sight: `app.scroll_to({label:?})` \
                 looks for one in it"
            )
        } else {
            missing
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Config, Element, KeyboardDismiss, PanAxis, Signal, column, horizontal_scroll, list, row,
        run, safe_area, scroll, signal, text, text_input,
    };

    fn button(name: impl Into<String>, taps: Signal<Vec<String>>) -> Element {
        let name = name.into();
        let own = name.clone();
        let tap = move || taps.update(|taps| taps.push(own.clone()));
        row()
            .size(200.0, 50.0)
            .shrink(0.0)
            .on_tap(tap)
            .child(text(name))
    }

    fn page(taps: Signal<Vec<String>>) -> Element {
        let lines = (0..40).map(|line| text(format!("Line {line}")).height(30.0).shrink(0.0));
        let content = scroll().fill().child(button("First", taps));
        content.children(lines).child(button("Save", taps))
    }

    fn open(root: impl FnOnce() -> Element) -> Headless {
        Headless::new(400.0, 600.0, 1.0, root)
    }

    fn is_whole(app: &Headless, label: &str, height: f32) -> bool {
        let [_, y, _, tall] = app.found(label).frame;
        tall == height && y >= 0.0 && y + tall <= 600.0
    }

    #[test]
    fn a_finger_goes_to_what_is_out_of_sight_and_back() {
        let taps = signal(Vec::new());
        let mut app = open(move || page(taps));
        app.scroll_to("Save");
        assert!(
            is_whole(&app, "Save", 50.0),
            "{:?}",
            app.found("Save").frame
        );
        app.tap("Save");
        app.scroll_to("First");
        assert!(is_whole(&app, "First", 50.0));
        app.tap("First");
        assert_eq!(taps.get(), ["Save", "First"], "and no drag was a tap");
    }

    #[test]
    fn a_tap_goes_to_what_is_out_of_sight() {
        let taps = signal(Vec::new());
        let mut app = open(move || page(taps));
        app.tap("Save");
        app.tap("First");
        assert_eq!(taps.get(), ["Save", "First"]);
    }

    #[test]
    #[should_panic(
        expected = "\"Save\" is out of sight, 700 points further down. A person scrolls there \
                    first, as `app.scroll_to(\"Save\")` does"
    )]
    fn what_a_screen_reader_does_out_of_sight_tells_the_way() {
        open(|| page(signal(Vec::new()))).act("Save", "Archive");
    }

    #[test]
    fn what_is_in_sight_stays_where_it_is() {
        let mut app = open(|| page(signal(Vec::new())));
        let before = app.found("Line 3").frame;
        app.scroll_to("Line 3");
        assert_eq!(app.found("Line 3").frame, before);
        app.drag_held([200.0, 300.0], [200.0, 285.0], 0.1);
        app.scroll_to("First");
        assert!(is_whole(&app, "First", 50.0), "a part of it was in sight");
    }

    fn rows(count: usize) -> Element {
        let line = |index: Signal<usize>| text(move || format!("Row {}", index.get()));
        list(count, 50.0, line).fill()
    }

    #[test]
    fn a_row_is_looked_for_to_the_end_of_its_list_and_back() {
        let mut app = open(|| rows(1_000));
        app.scroll_to("Row 300");
        assert!(is_whole(&app, "Row 300", 50.0));
        app.scroll_to("Row 50");
        assert!(app.find("Row 5").is_some_and(|row| row.label != "Row 5"));
        app.scroll_to("Row 5");
        assert_eq!(
            app.found("Row 5").label,
            "Row 5",
            "and not another that begins alike"
        );
    }

    #[test]
    #[should_panic(expected = "A list makes its rows as they come in sight: `app.scroll_to(")]
    fn a_tap_on_a_row_that_is_not_made_yet_tells_the_way() {
        open(|| rows(1_000)).tap("Row 300");
    }

    #[test]
    #[should_panic(expected = "nor in what scrolls, which was gone through to its ends")]
    fn a_label_that_is_nowhere_is_told() {
        open(|| rows(100)).scroll_to("Dune");
    }

    #[test]
    #[should_panic(expected = "which was gone through for 1000 drags")]
    fn a_list_that_is_too_long_is_told() {
        open(|| rows(1_000_000)).scroll_to("Row 999999");
    }

    #[test]
    fn what_is_in_a_shelf_of_a_page_takes_both_ways() {
        let taps = signal(Vec::new());
        let mut app = open(move || {
            let cards = (0..20).map(|card| button(format!("Card {card}"), taps));
            let shelf = horizontal_scroll().height(60.0).shrink(0.0).children(cards);
            let space = || row().height(900.0).shrink(0.0);
            scroll().fill().child(space()).child(shelf).child(space())
        });
        app.scroll_to("Card 15");
        app.tap("Card 15");
        assert_eq!(taps.get(), ["Card 15"]);
        let [x, _, width, _] = app.found("Card 15").frame;
        assert!(x >= 0.0 && width == 200.0, "{x} {width}");
    }

    #[test]
    fn a_finger_turns_the_pages_of_a_gallery() {
        let mut app = open(|| {
            let page = |page| {
                row()
                    .size(400.0, 600.0)
                    .shrink(0.0)
                    .child(text(format!("Page {page}")))
            };
            horizontal_scroll()
                .fill()
                .paged()
                .children((0..8).map(page))
        });
        app.scroll_to("Page 5");
        assert_eq!(app.found("Page 5").frame[0], 0.0);
        app.scroll_to("Page 2");
        assert_eq!(app.found("Page 2").frame[0], 0.0);
    }

    #[test]
    fn a_finger_goes_beside_what_takes_its_drags() {
        let panned = signal(0);
        let mut app = open(move || {
            let map = row()
                .size(300.0, 2_000.0)
                .shrink(0.0)
                .align_self(crate::Align::Center);
            let map = map.on_pan(PanAxis::Vertical, move |_| panned.update(|it| *it += 1));
            scroll()
                .fill()
                .child(map.background(crate::Rgba::BLACK))
                .child(text("Below the map"))
        });
        app.scroll_to("Below the map");
        assert!(app.find("Below the map").is_some());
        assert_eq!(panned.get(), 0, "the map stays where it is");
    }

    #[test]
    #[should_panic(expected = "does not scroll there: something in it or over it takes the drag")]
    fn a_page_with_no_place_for_a_finger_is_told() {
        let map = || {
            let map = row()
                .size(400.0, 2_000.0)
                .shrink(0.0)
                .background(crate::Rgba::BLACK);
            let map = map.on_touch(|_| ());
            scroll().fill().child(map).child(text("Below the map"))
        };
        open(map).scroll_to("Below the map");
    }

    #[test]
    #[should_panic(expected = "and a finger does not scroll there: it is locked")]
    fn a_page_that_is_locked_is_told() {
        open(|| page(signal(Vec::new())).scroll_locked(true)).scroll_to("Save");
    }

    #[test]
    #[should_panic(expected = "and nothing scrolls to it: what has more in it than room for it")]
    fn what_a_box_cuts_off_is_told() {
        let cut = || {
            let space = row().height(300.0).shrink(0.0);
            column()
                .height(200.0)
                .clip()
                .child(space)
                .child(text("Save"))
        };
        open(cut).tap("Save");
    }

    #[test]
    fn what_is_under_the_keyboard_comes_over_it() {
        let taps = signal(Vec::new());
        let form = move || {
            let field = text_input(signal(String::new())).placeholder("Title");
            let field = field.height(40.0).shrink(0.0);
            let space = row().height(560.0).shrink(0.0);
            let page = scroll().fill().keyboard_dismiss(KeyboardDismiss::Never);
            let page = page.content_insets(safe_area).child(field).child(space);
            page.child(button("Save", taps))
        };
        let mut app = Headless::launch(move || run(Config::default(), form));
        app.tap("Title");
        app.scroll_to("Save");
        app.tap("Save");
        assert!(app.is_keyboard_shown() && taps.get() == ["Save"]);
    }

    #[test]
    fn what_a_page_loads_at_its_end_is_found() {
        let count = signal(20);
        let mut app = open(move || {
            let is_near = signal(false);
            crate::effect(move || {
                if is_near.get() && count.get_untracked() < 200 {
                    count.update(|count| *count += 20);
                }
            });
            let line = |index: Signal<usize>| text(move || format!("Row {}", index.get()));
            list(count, 50.0, line).fill().near_end(200.0, is_near)
        });
        app.scroll_to("Row 150");
        assert!(app.find("Row 150").is_some());
    }

    #[test]
    fn a_page_that_another_thread_brings_is_waited_for() {
        let count = signal(0);
        let mut app = open(move || {
            let is_near = signal(false);
            crate::effect(move || {
                if count.get() == 0 || is_near.get() && count.get() < 100 {
                    crate::spawn(async move {
                        let slow = || std::thread::sleep(std::time::Duration::from_millis(30));
                        crate::background(slow).await;
                        count.update(|count| *count += 20);
                    });
                }
            });
            let line = |index: Signal<usize>| text(move || format!("Row {}", index.get()));
            list(count, 50.0, line).fill().near_end(200.0, is_near)
        });
        app.scroll_to("Row 90");
        assert!(is_whole(&app, "Row 90", 50.0));
    }

    #[test]
    fn words_that_fit_better_come_first() {
        assert_eq!(fit("Row 5", "Row 5"), Some(Fit::Whole));
        assert_eq!(fit("Row 5, late", "Row 5"), Some(Fit::Words));
        assert_eq!(fit("Row 50", "Row 5"), Some(Fit::Part));
        assert_eq!(fit("Row 50 and Row 5", "Row 5"), Some(Fit::Words));
        assert_eq!(fit("Row 4", "Row 5"), None);
        assert_eq!(fit("Àrvore", "rvore"), Some(Fit::Part));
    }
}
