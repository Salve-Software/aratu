//! How days and numbers are written in the language and region of the user, or in those of a tag.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_foundation::{
    NSArray, NSCalendar, NSCalendarIdentifierGregorian, NSDateComponents, NSDateFormatter,
    NSFormattingContext, NSLocale, NSNotification, NSNotificationCenter, NSNumber,
    NSNumberFormatter, NSNumberFormatterStyle, NSRelativeDateTimeFormatter,
    NSRelativeDateTimeFormatterStyle, NSString, NSSystemClockDidChangeNotification,
    NSSystemTimeZoneDidChangeNotification, NSTimeZone,
};

const MONDAY: usize = 2;

/// Returns the tags of the languages that the user reads, the first one first.
pub fn tags_of_user() -> Option<Vec<String>> {
    Some(texts(&NSLocale::preferredLanguages()))
}

/// Returns the name of the time zone of the user. Foundation has the first one that it read until it is told
/// to forget it.
pub fn time_zone() -> Option<String> {
    NSTimeZone::resetSystemTimeZone();
    Some(NSTimeZone::systemTimeZone().name().to_string())
}

/// Tells each time that the clock or the time zone is set, for as long as the process lives.
#[expect(unsafe_code, reason = "Foundation has the names, and calls the block")]
pub fn watch_clocks(tell: fn()) {
    let on_news = RcBlock::new(move |_: NonNull<NSNotification>| tell());
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: both names live as long as the process, and the block may be called on any thread.
    unsafe {
        for name in [
            NSSystemClockDidChangeNotification,
            NSSystemTimeZoneDidChangeNotification,
        ] {
            let told =
                center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &on_news);
            std::mem::forget(told);
        }
    }
}

/// Returns the language tag, the months and the days from Monday; the first day of a week, where
/// Monday is 0; and whether the clock has 24 hours. They are those of the user if no tag is given.
pub fn read(tag: Option<&str>) -> Option<(Vec<String>, u8, bool)> {
    let locale = locale_of(tag);
    let calendar = calendar_in(&locale)?;
    let mut words = vec![tag.map_or_else(|| tag_of(&locale), String::from)];
    words.extend(texts(&calendar.standaloneMonthSymbols()));
    words.extend(from_monday(&calendar.shortStandaloneWeekdaySymbols()));
    let first_weekday = match tag {
        Some(_) => calendar.firstWeekday(),
        None => NSCalendar::currentCalendar().firstWeekday(),
    };
    let first_weekday = (first_weekday + 7 - MONDAY) % 7;
    let hour = NSString::from_str("j");
    let pattern = NSDateFormatter::dateFormatFromTemplate_options_locale(&hour, 0, Some(&locale));
    let uses_24_hours = pattern.is_none_or(|pattern| !pattern.to_string().contains('a'));
    Some((words, first_weekday as u8, uses_24_hours))
}

/// Returns the order in which some parts of a day are written, and what is between them, as `d MMM y` for
/// `yMMMd`.
pub fn date_pattern(parts: &str, tag: Option<&str>) -> Option<String> {
    let locale = in_gregorian(&locale_of(tag));
    let parts = NSString::from_str(parts);
    let pattern = NSDateFormatter::dateFormatFromTemplate_options_locale(&parts, 0, Some(&locale));
    pattern.map(|pattern| pattern.to_string())
}

/// Returns the twelve names that `MMMM` or another part has, the seven from Monday, or both halves of a
/// day.
pub fn date_names(part: &str, tag: Option<&str>) -> Option<Vec<String>> {
    let calendar = calendar_in(&locale_of(tag))?;
    let names = match part {
        "MMMM" => texts(&calendar.monthSymbols()),
        "MMM" => texts(&calendar.shortMonthSymbols()),
        "MMMMM" => texts(&calendar.veryShortMonthSymbols()),
        "LLLL" => texts(&calendar.standaloneMonthSymbols()),
        "LLL" => texts(&calendar.shortStandaloneMonthSymbols()),
        "LLLLL" => texts(&calendar.veryShortStandaloneMonthSymbols()),
        "EEEE" => from_monday(&calendar.weekdaySymbols()),
        "EEE" => from_monday(&calendar.shortWeekdaySymbols()),
        "EEEEE" => from_monday(&calendar.veryShortWeekdaySymbols()),
        "cccc" => from_monday(&calendar.standaloneWeekdaySymbols()),
        "ccc" => from_monday(&calendar.shortStandaloneWeekdaySymbols()),
        "ccccc" => from_monday(&calendar.veryShortStandaloneWeekdaySymbols()),
        "a" => [calendar.AMSymbol(), calendar.PMSymbol()]
            .map(|half| half.to_string())
            .into(),
        _ => return None,
    };
    Some(names)
}

/// Writes a number, a percentage if `unit` is `%`, or money in the currency that it names. A currency has
/// decimals of its own if none are given.
pub fn number(value: f64, decimals: Option<u8>, unit: &str, tag: Option<&str>) -> Option<String> {
    let formatter = NSNumberFormatter::new();
    formatter.setLocale(Some(&locale_of(tag)));
    formatter.setNumberStyle(match unit {
        "" => NSNumberFormatterStyle::DecimalStyle,
        "%" => NSNumberFormatterStyle::PercentStyle,
        _ => NSNumberFormatterStyle::CurrencyStyle,
    });
    if !matches!(unit, "" | "%") {
        formatter.setCurrencyCode(Some(&NSString::from_str(unit)));
    }
    if let Some(decimals) = decimals {
        formatter.setMinimumFractionDigits(decimals.into());
        formatter.setMaximumFractionDigits(decimals.into());
    }
    let written = formatter.stringFromNumber(&NSNumber::new_f64(value));
    written.map(|written| written.to_string())
}

/// Writes how far another moment is, as "3 minutes ago" for -3 of a `minute`, or "Yesterday".
pub fn relative_time(count: i32, unit: &str, tag: Option<&str>) -> Option<String> {
    let components = NSDateComponents::new();
    let count = count as isize;
    match unit {
        "second" => components.setSecond(count),
        "minute" => components.setMinute(count),
        "hour" => components.setHour(count),
        "day" => components.setDay(count),
        "week" => components.setWeekOfMonth(count),
        "month" => components.setMonth(count),
        _ => components.setYear(count),
    }
    let formatter = NSRelativeDateTimeFormatter::new();
    formatter.setLocale(Some(&locale_of(tag)));
    formatter.setDateTimeStyle(NSRelativeDateTimeFormatterStyle::Named);
    formatter.setFormattingContext(NSFormattingContext::BeginningOfSentence);
    let written = formatter.localizedStringFromDateComponents(&components);
    Some(written.to_string())
}

fn locale_of(tag: Option<&str>) -> Retained<NSLocale> {
    tag.map_or_else(NSLocale::currentLocale, named)
}

fn named(identifier: &str) -> Retained<NSLocale> {
    NSLocale::initWithLocaleIdentifier(NSLocale::alloc(), &NSString::from_str(identifier))
}

// Persian and Arabic have other calendars at first, and Aratu has only this one.
fn in_gregorian(locale: &NSLocale) -> Retained<NSLocale> {
    let identifier = locale.localeIdentifier().to_string();
    let sign = if identifier.contains('@') { ';' } else { '@' };
    named(&format!("{identifier}{sign}calendar=gregorian"))
}

fn calendar_in(locale: &NSLocale) -> Option<Retained<NSCalendar>> {
    // SAFETY: Foundation exports it as an immutable string constant.
    let identifier = unsafe { NSCalendarIdentifierGregorian };
    let calendar = NSCalendar::initWithCalendarIdentifier(NSCalendar::alloc(), identifier)?;
    calendar.setLocale(Some(locale));
    Some(calendar)
}

// What the user chose apart, such as other digits, comes after an `@`.
fn tag_of(locale: &NSLocale) -> String {
    let identifier = locale.localeIdentifier().to_string();
    let tag = identifier.split('@').next().unwrap_or_default();
    tag.replace('_', "-")
}

fn from_monday(names: &NSArray<NSString>) -> Vec<String> {
    let mut names = texts(names);
    if !names.is_empty() {
        names.rotate_left(1);
    }
    names
}

fn texts(names: &NSArray<NSString>) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    static TOLD: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn a_clock_and_a_time_zone_that_are_set_are_told() {
        watch_clocks(|| {
            TOLD.fetch_add(1, Ordering::Relaxed);
        });
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: Foundation exports both as immutable string constants.
        let names = unsafe {
            [
                NSSystemClockDidChangeNotification,
                NSSystemTimeZoneDidChangeNotification,
            ]
        };
        for (told, name) in names.into_iter().enumerate() {
            // SAFETY: nothing is sent along.
            unsafe { center.postNotificationName_object(name, None) };
            assert!(TOLD.load(Ordering::Relaxed) > told, "{name}");
        }
    }
}
