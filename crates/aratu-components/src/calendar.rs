//! A calendar to choose a day from, or to show something for each day.

mod bands;
mod day;
pub(crate) mod look;

use std::f32::consts::FRAC_PI_2;
use std::ops::RangeInclusive;
use std::rc::Rc;

use aratu_ui::{
    Date, Element, Haptic, Icon, Insets, IntoProp, Justify, Locale, Memo, Pan, PanAxis, PanPhase,
    Phrase, Rgba, Role, Signal, Spring, TextAlign, Weight, batch, column, effect, haptic, icon,
    locale, memo, number, one_of, row, signal, spring, spring_from, stop_animation, text, untrack,
};

use crate::button::{icon_button, show_press};
use crate::grab::grab;
use crate::icons;
use crate::theme;
use crate::wheel::wheel;
use bands::bands;
use day::{Day, looked_day};
use look::DayLook;

const CELL_HEIGHT: f32 = 42.0;
const MARK_SIZE: f32 = 38.0;
const WEEKS: usize = 6;
const YEARS_AROUND: i32 = 120;
const COAST_SECONDS: f32 = 0.15;
const MOST_GROWTH: f32 = 1.4;
const PALE_ARROW: f32 = 0.3;
const PALE_DAY: f32 = 0.4;
const MOTION: Spring = Spring::new(3.0, 1.0);

/// A calendar that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Calendar {
    days: Days,
    month: Option<Signal<Date>>,
}

type LookOf = Rc<dyn Fn(Date) -> DayLook>;
type Range = RangeInclusive<Date>;

#[derive(Clone)]
enum Allowed {
    Always(Range),
    ByWhatIsRead(Memo<Range>),
}

impl Allowed {
    fn get(&self) -> Range {
        match self {
            Self::Always(range) => range.clone(),
            Self::ByWhatIsRead(range) => range.get(),
        }
    }

    fn now(&self) -> Range {
        untrack(|| self.get())
    }
}

#[derive(Clone)]
struct Days {
    selected: Option<Signal<Option<Date>>>,
    range: Allowed,
    looks: Option<LookOf>,
}

impl Days {
    fn row_height(&self) -> f32 {
        if self.looks.is_some() {
            day::ROW_HEIGHT
        } else {
            CELL_HEIGHT
        }
    }

    fn gap(&self) -> f32 {
        if self.looks.is_some() { 8.0 } else { 4.0 }
    }
}

/// A month with its days, to choose one. A swipe or the arrows change the month, and a tap on its
/// name chooses another one or another year.
pub fn calendar(selected: Signal<Option<Date>>) -> Calendar {
    let around = selected.get_untracked().unwrap_or_else(Date::today);
    Calendar::around(around, Some(selected))
}

/// A month that only shows something for each day, such as how much was done on it: what `looks` returns, which is
/// called again when a signal changes that it read. No day is chosen in it.
pub fn calendar_view(looks: impl Fn(Date) -> DayLook + 'static) -> Calendar {
    Calendar::around(untrack(Date::today), None).looks(looks)
}

impl Calendar {
    fn around(day: Date, selected: Option<Signal<Option<Date>>>) -> Self {
        let months = YEARS_AROUND * 12;
        let days = Days {
            selected,
            range: Allowed::Always(day.add_months(-months)..=day.add_months(months)),
            looks: None,
        };
        Self { days, month: None }
    }

    /// Allows only the days of a range. One that begins or ends today is given as a closure, which goes on with
    /// the clock: `calendar_view(looks).range(move || first..=Date::today())`.
    pub fn range<Kind>(mut self, range: impl IntoProp<RangeInclusive<Date>, Kind>) -> Self {
        self.days.range = match range.into_prop().split() {
            Ok(range) => Allowed::Always(range),
            Err(read) => Allowed::ByWhatIsRead(memo(read)),
        };
        self
    }

    /// Shows more on each day of the range than its number, as `calendar_view` does: what is booked, what a day costs.
    pub fn looks(mut self, looks: impl Fn(Date) -> DayLook + 'static) -> Self {
        self.days.looks = Some(Rc::new(looks));
        self
    }

    /// Binds the month that is shown to a signal of a day in it, both ways, as to load what it shows.
    pub fn month(mut self, month: Signal<Date>) -> Self {
        self.month = Some(month);
        self
    }
}

fn choose(selected: Signal<Option<Date>>, date: Date) {
    if selected.get_untracked() != Some(date) {
        haptic(Haptic::Selection);
        selected.set(Some(date));
    }
}

#[derive(Clone)]
struct Pages {
    origin: i32,
    position: Signal<f32>,
    target: Signal<i32>,
    range: Allowed,
}

impl Pages {
    fn new(day: Date, range: Allowed) -> Self {
        let allowed = range.now();
        let day = day.clamp(*allowed.start(), *allowed.end());
        Self {
            origin: month_index(day),
            position: signal(0.0),
            target: signal(0),
            range,
        }
    }

    fn limit(&self, page: i32) -> i32 {
        self.limit_to(&self.range.now(), page)
    }

    fn limit_to(&self, range: &Range, page: i32) -> i32 {
        let first = month_index(*range.start()) - self.origin;
        page.clamp(first, self.last_of(range))
    }

    fn last_of(&self, range: &Range) -> i32 {
        month_index(*range.end()) - self.origin
    }

    // Who looks at the last month that there is, as at this one, goes on to the next with it.
    fn go_on_with(&self, range: Memo<Range>) {
        let pages = self.clone();
        let mut last = self.last_of(&range.get_untracked());
        effect(move || {
            let before = std::mem::replace(&mut last, pages.last_of(&range.get()));
            let shown = pages.target.get_untracked();
            let page = pages.limit(if shown == before { last } else { shown });
            if page != shown {
                pages.show(page);
            }
        });
    }

    fn go_to(&self, page: i32, speed: f32) {
        let page = self.limit(page);
        self.target.set(page);
        spring_from(self.position, page as f32, speed, MOTION);
    }

    fn turn(&self, by: i32) {
        let page = self.limit(self.target.get_untracked() + by);
        self.target.set(page);
        spring(self.position, page as f32, MOTION);
    }

    fn jump_to(&self, page: i32) {
        let page = self.limit(page);
        stop_animation(self.position);
        self.target.set(page);
        self.position.set(page as f32);
    }

    // A tap on a day changes no month, and neither does an arrow the day.
    fn follow(&self, selected: Signal<Option<Date>>) {
        let pages = self.clone();
        let mut known = selected.get_untracked();
        effect(move || {
            let day = selected.get();
            if std::mem::replace(&mut known, day) != day
                && let Some(day) = day
            {
                pages.show(month_index(day) - pages.origin);
            }
        });
    }

    // A month that is not in the range becomes the nearest one, also in the signal.
    fn share(&self, month: Signal<Date>) {
        let pages = self.clone();
        effect(move || {
            let page = month_index(month.get()) - pages.origin;
            if page != pages.target.get_untracked() {
                pages.show(page);
            }
            let shown = pages.target.get_untracked();
            if page != shown {
                month.set(month_at(pages.origin + shown));
            }
        });
        let pages = self.clone();
        effect(move || {
            let shown = pages.origin + pages.target.get();
            if month_index(month.get_untracked()) != shown {
                month.set(month_at(shown));
            }
        });
    }

    fn show(&self, page: i32) {
        let by = page - self.target.get_untracked();
        if by.abs() <= 1 {
            self.turn(by);
        } else {
            self.jump_to(page);
        }
    }

    fn can_turn(&self, by: i32) -> bool {
        let now = self.target.get();
        self.limit_to(&self.range.get(), now + by) != now
    }

    fn opacity_of_turn(&self, by: i32) -> f32 {
        if self.can_turn(by) {
            1.0
        } else {
            theme::shown().seen_though_pale(PALE_ARROW)
        }
    }

    fn drag(self) -> impl FnMut(Pan) {
        let mut start = None;
        move |pan| {
            let from = grab(&mut start, self.position);
            let width = pan.size[0].max(1.0);
            let position = from - pan.by[0] / width;
            self.position.set(position);
            if pan.phase != PanPhase::Moved {
                start = None;
                let speed = -pan.speed[0] / width;
                let near = from.round() as i32;
                let page = (position + speed * COAST_SECONDS).round() as i32;
                self.go_to(page.clamp(near - 1, near + 1), speed);
            }
        }
    }
}

impl From<Calendar> for Element {
    #[track_caller]
    fn from(calendar: Calendar) -> Self {
        let Calendar { days, month } = calendar;
        let locale = Rc::new(locale());
        let shown = month.map(Signal::get_untracked);
        let shown = shown.or_else(|| days.selected?.get_untracked());
        let pages = Pages::new(
            shown.unwrap_or_else(|| untrack(Date::today)),
            days.range.clone(),
        );
        if let Some(selected) = days.selected {
            pages.follow(selected);
        }
        if let Some(month) = month {
            pages.share(month);
        }
        if let Allowed::ByWhatIsRead(range) = days.range {
            pages.go_on_with(range);
        }
        let is_choosing_month = signal(false);
        let header = header(&pages, is_choosing_month);
        let page = move |is_choosing| {
            if is_choosing {
                let height = days.row_height() * WEEKS as f32 + days.gap() + 16.0;
                month_and_year(&pages, &locale).height(height)
            } else {
                month_pages(&days, &pages, &locale)
            }
        };
        column()
            .shrink(0.0)
            .gap(4.0)
            .child(header)
            .child(one_of(is_choosing_month, page))
    }
}

fn month_index(day: Date) -> i32 {
    day.year() * 12 + i32::from(day.month()) - 1
}

fn month_at(index: i32) -> Date {
    let (year, month) = (index.div_euclid(12), index.rem_euclid(12) as u8 + 1);
    Date::new(year, month, 1).expect("each month has a first day")
}

fn header(pages: &Pages, is_choosing_month: Signal<bool>) -> Element {
    let (target, origin) = (pages.target, pages.origin);
    let name = move || month_at(origin + target.get()).written("MMMM y");
    let press = signal(0.0);
    let turned = signal(0.0);
    effect(move || {
        let target = if is_choosing_month.get() { 1.0 } else { 0.0 };
        if untrack(|| turned.get()) != target {
            spring(turned, target, MOTION);
        }
    });
    let arrow = icon(icons::RIGHT)
        .font_size(16.0)
        .color(theme::accent)
        .rotation(move || turned.get() * FRAC_PI_2);
    let title = row()
        .min_height(44.0)
        .center()
        .gap(4.0)
        .padding_edges(Insets::horizontal(14.0))
        .radius(theme::radius())
        .background(move || theme::text().with_opacity(press.get() * 0.07))
        .on_press(move |is_down| show_press(press, is_down))
        .on_tap(move || is_choosing_month.update(|is_choosing| *is_choosing = !*is_choosing))
        .child(
            text(name)
                .font_size(17.0)
                .max_text_scale(MOST_GROWTH)
                .weight(Weight::SEMIBOLD)
                .color(theme::text)
                .max_lines(2),
        )
        .child(arrow);
    let turn = |image: Icon, name: Phrase, by: i32| {
        let [turned, seen, told] = [(); 3].map(|()| pages.clone());
        icon_button(image, name.text(), move || turned.turn(by))
            .opacity(move || seen.opacity_of_turn(by))
            .accessibility_disabled(move || !told.can_turn(by))
    };
    row()
        .center()
        .child(title)
        .child(row().flex(1.0))
        .child(turn(icons::LEFT, Phrase::PreviousMonth, -1))
        .child(turn(icons::RIGHT, Phrase::NextMonth, 1))
}

fn month_pages(days: &Days, pages: &Pages, locale: &Rc<Locale>) -> Element {
    let first = usize::from(locale.first_weekday);
    let weekdays = (0..7).map(|at| {
        text(locale.weekdays[(first + at) % 7].clone())
            .flex(1.0)
            .text_align(TextAlign::Center)
            .font_size(12.0)
            .max_text_scale(MOST_GROWTH)
            .weight(Weight::SEMIBOLD)
            .color(theme::muted_text)
            .max_lines(1)
    });
    let (position, origin) = (pages.position, pages.origin);
    let visible = memo(move || {
        let position = position.get();
        (position.floor() as i32, position.ceil() as i32)
    });
    let height = days.row_height() * WEEKS as f32;
    let gap = days.gap();
    let (days, first_weekday) = (days.clone(), locale.first_weekday);
    let today = memo(Date::today);
    let range = days.range.clone();
    let page = move |(page, today, range): (i32, Date, Range)| {
        month_page(month_at(origin + page), today, &range, &days, first_weekday)
            .absolute()
            .inset(0.0)
            .slide(move || [page as f32 - position.get(), 0.0])
    };
    let days = column()
        .clip()
        .height(height)
        .shrink(0.0)
        .on_pan(PanAxis::Horizontal, pages.clone().drag())
        .each_value(
            move || {
                let ((first, last), today, range) = (visible.get(), today.get(), range.get());
                let pages = first..=last;
                pages.map(|page| (page, today, range.clone())).collect()
            },
            page,
        );
    column()
        .gap(gap)
        .child(row().children(weekdays))
        .child(days)
}

fn month_page(first: Date, today: Date, range: &Range, days: &Days, first_weekday: u8) -> Element {
    let blanks = usize::from((first.weekday() + 7 - first_weekday) % 7);
    let count = (first.add_months(1).days_since_epoch() - first.days_since_epoch()) as usize;
    let looks = days.looks.as_ref().map(|looks| {
        let look_of = |at| {
            let (day, looks) = (first.add_days(at as i32), Rc::clone(looks));
            let is_allowed = range.contains(&day);
            memo(move || {
                if is_allowed {
                    looks(day)
                } else {
                    DayLook::plain()
                }
            })
        };
        (0..count).map(look_of).collect::<Vec<_>>()
    });
    let weeks = (0..WEEKS).map(|week| {
        let cells = (0..7).map(|weekday| {
            let at = week * 7 + weekday;
            if at < blanks || at >= blanks + count {
                return row().flex(1.0);
            }
            let date = first.add_days((at - blanks) as i32);
            let day = Day {
                date,
                is_today: date == today,
                is_allowed: range.contains(&date),
            };
            let cell = match (&looks, days.selected) {
                (Some(looks), selected) => looked_day(day, looks[at - blanks], selected),
                (None, selected) => day_cell(day, selected),
            };
            cell.accessibility_label(move || date.written("EEEE d MMMM y"))
        });
        row().height(days.row_height()).children(cells)
    });
    let page = column().children(weeks);
    match &looks {
        Some(looks) => column()
            .child(bands(blanks, looks.clone()).absolute().inset(0.0))
            .child(page.relative()),
        None => page,
    }
}

fn day_cell(day: Day, selected: Option<Signal<Option<Date>>>) -> Element {
    let Day {
        date,
        is_today,
        is_allowed,
    } = day;
    let is_selected = move || selected.is_some_and(|selected| selected.get() == Some(date));
    let color = move || {
        let shown = theme::shown();
        let colors = shown.colors;
        if is_selected() {
            colors.on_accent
        } else if !is_allowed {
            colors
                .muted_text
                .with_opacity(shown.seen_though_pale(PALE_DAY))
        } else if is_today {
            colors.accent
        } else {
            colors.text
        }
    };
    let mark = move || {
        if is_selected() {
            theme::accent()
        } else {
            Rgba::TRANSPARENT
        }
    };
    let weight = if is_today {
        Weight::BOLD
    } else {
        Weight::REGULAR
    };
    let number = text(number(date.day(), 0))
        .font_size(16.0)
        .max_text_scale(MOST_GROWTH)
        .weight(weight)
        .color(color);
    let circle = row()
        .size(MARK_SIZE, MARK_SIZE)
        .radius(MARK_SIZE / 2.0)
        .center()
        .justify(Justify::Center)
        .background(mark)
        .child(number);
    let choose = move || {
        if let Some(selected) = selected.filter(|_| is_allowed) {
            choose(selected, date);
        }
    };
    row()
        .flex(1.0)
        .center()
        .justify(Justify::Center)
        .on_tap(choose)
        .accessibility_role(Role::Button)
        .accessibility_selected(is_selected)
        .accessibility_disabled(move || !is_allowed)
        .child(circle)
}

fn month_and_year(pages: &Pages, locale: &Rc<Locale>) -> Element {
    let shown = month_at(pages.origin + pages.target.get_untracked());
    let range = pages.range.now();
    let (first_year, last_year) = (range.start().year(), range.end().year());
    let month = signal(usize::from(shown.month()) - 1);
    let year = signal((shown.year() - first_year) as usize);
    let show = move |shown: Date| {
        batch(|| {
            month.set(usize::from(shown.month()) - 1);
            year.set((shown.year() - first_year) as usize);
        });
    };
    let (turned, followed) = (pages.clone(), pages.clone());
    effect(move || {
        let index = (first_year + year.get() as i32) * 12 + month.get() as i32;
        turned.jump_to(index - turned.origin);
        show(month_at(turned.origin + turned.target.get_untracked()));
    });
    effect(move || show(month_at(followed.origin + followed.target.get())));
    let names = Rc::clone(locale);
    let months = wheel(month, 12, move |month| names.months[month].clone());
    let years = wheel(year, (last_year - first_year + 1) as usize, move |year| {
        month_at((first_year + year as i32) * 12).written("y")
    });
    let wheels = row()
        .gap(8.0)
        .child(column().flex(1.0).child(months.label(Phrase::Month.text())))
        .child(column().flex(1.0).child(years.label(Phrase::Year.text())));
    column().justify(Justify::Center).child(wheels)
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, Time};

    use super::*;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::new(year, month, day).expect("a day of the calendar")
    }

    fn app(calendar: impl Fn() -> Calendar + 'static) -> Headless {
        Headless::new(350.0, 400.0, 1.0, move || column().fill().child(calendar()))
    }

    #[test]
    fn the_month_of_today_is_shown_and_a_day_is_chosen() {
        let day = signal(None);
        let mut app = app(move || calendar(day));
        assert!(app.find("January 2026").is_some());
        let first = app.find("January 1, 2026").expect("a day").frame;
        let column = (first[0] / 50.0).round();
        assert_eq!(column, 3.0, "a Thursday, in weeks that start on Monday");

        app.tap("January 20, 2026");
        assert_eq!(day.get(), Some(date(2026, 1, 20)));
        app.settle();
        let found = app.find("January 20, 2026").expect("a day");
        assert!(found.state.selected);
    }

    fn is_marked(app: &mut Headless, day: &str) -> bool {
        let frame = app.find(day).expect("a day").frame;
        let [x, y, wide, tall] = frame.map(|side| side as usize);
        let picture = app.picture();
        let (pixels, row_bytes) = (picture.pixels(), picture.width() as usize * 4);
        let rows = pixels.chunks_exact(row_bytes).skip(y).take(tall);
        let mut pixels = rows.flat_map(|row| row[x * 4..(x + wide) * 4].chunks_exact(4));
        pixels.any(|pixel| pixel[2] > pixel[0].saturating_add(80))
    }

    #[test]
    fn the_mark_of_today_goes_on_to_the_next_day() {
        let marked = |app: &mut Headless| {
            let days = ["January 15, 2026", "January 16, 2026"];
            days.map(|day| is_marked(app, day))
        };
        let mut app = app(|| calendar(signal(None)));
        assert_eq!(marked(&mut app), [true, false]);
        app.set_local_time(date(2026, 1, 16), Time::default());
        assert_eq!(marked(&mut app), [false, true]);
    }

    #[test]
    fn arrows_and_swipes_turn_one_page_at_a_time() {
        let day = signal(Some(date(2026, 1, 31)));
        let mut app = app(move || calendar(day));
        app.tap("Next month");
        app.tap("Next month");
        app.settle();
        assert!(app.find("March 31, 2026").is_some());
        assert!(
            app.find("January 31, 2026").is_none(),
            "only one is mounted"
        );

        app.drag([50.0, 200.0], [300.0, 200.0], 0.05);
        app.settle();
        assert!(app.find("February 28, 2026").is_some());
        app.drag([200.0, 200.0], [180.0, 200.0], 1.0);
        app.settle();
        assert!(app.find("February 2026").is_some(), "too short a drag");
        assert_eq!(day.get(), Some(date(2026, 1, 31)), "it is only looked at");
    }

    #[test]
    fn days_outside_of_the_range_cannot_be_chosen_nor_reached() {
        let day = signal(None);
        let mut app = app(move || calendar(day).range(date(2026, 1, 10)..=date(2026, 2, 3)));
        app.tap("January 9, 2026");
        assert_eq!(day.get(), None);
        app.tap("Previous month");
        app.settle();
        assert!(app.find("January 2026").is_some());
        for _ in 0..3 {
            app.tap("Next month");
        }
        app.settle();
        app.tap("February 4, 2026");
        assert_eq!(day.get(), None);
        app.tap("February 3, 2026");
        assert_eq!(day.get(), Some(date(2026, 2, 3)));
    }

    #[test]
    fn a_range_that_ends_today_goes_on_with_the_clock() {
        let looks = |_| DayLook::ring(1.0).label("Done");
        let range = || date(2025, 11, 1)..=Date::today();
        let mut app = app(move || calendar_view(looks).range(range));
        let said = |app: &Headless, day: &str| app.find(day).expect("a day").value.clone();
        assert_eq!(said(&app, "January 15, 2026"), "Done");
        assert_eq!(said(&app, "January 16, 2026"), "");
        let go_to = |app: &mut Headless, day| {
            app.set_local_time(day, Time::default());
            app.settle();
        };
        go_to(&mut app, date(2026, 1, 16));
        assert_eq!(said(&app, "January 16, 2026"), "Done");

        go_to(&mut app, date(2026, 2, 1));
        assert_eq!(said(&app, "February 1, 2026"), "Done", "it is this month");
        app.tap("Previous month");
        app.settle();
        go_to(&mut app, date(2026, 3, 1));
        assert!(app.find("January 2026").is_some(), "one that is looked at");
        for _ in 0..2 {
            app.tap("Next month");
            app.settle();
        }
        assert_eq!(said(&app, "March 1, 2026"), "Done");
    }

    #[test]
    fn a_month_that_is_no_longer_allowed_is_left() {
        let first = signal(date(2026, 1, 10));
        let range = move || first.get()..=first.get().add_months(2);
        let mut app = app(move || calendar(signal(None)).range(range));
        first.set(date(2026, 2, 3));
        app.settle();
        assert!(app.find("February 2026").is_some());
    }

    #[test]
    fn a_far_year_is_chosen_with_the_wheels() {
        let day = signal(Some(date(1990, 7, 4)));
        let mut app = app(move || calendar(day));
        app.tap("July 1990");
        app.settle();
        let year = app.find("Year").expect("the wheel of years");
        assert_eq!(year.value, "1990");
        let [x, y, w, h] = year.frame;
        let middle = [x + w / 2.0, y + h / 2.0];
        app.drag(middle, [middle[0], middle[1] - 3.0 * 38.0], 3.0);
        app.settle();
        app.tap("July 1993");
        app.settle();
        app.tap("July 5, 1993");
        assert_eq!(day.get(), Some(date(1993, 7, 5)));
    }
}
