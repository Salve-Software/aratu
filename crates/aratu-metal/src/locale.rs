//! How dates are written in the language and region of the user.

use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_foundation::{
    NSArray, NSCalendar, NSCalendarIdentifierGregorian, NSDateFormatter, NSLocale, NSString,
};

const MONDAY: usize = 2;

/// Returns the tags of the languages that the user reads, the first one first.
pub fn languages() -> Vec<String> {
    texts(&NSLocale::preferredLanguages())
}

/// Returns the language tag, the months and the days from Monday; the first day of a week, where
/// Monday is 0; and whether the clock has 24 hours. They are those of the user if no tag is given.
pub fn read(tag: Option<&str>) -> (Vec<String>, u8, bool) {
    let locale = tag.map_or_else(NSLocale::currentLocale, of_tag);
    // SAFETY: Foundation exports it as an immutable string constant.
    let identifier = unsafe { NSCalendarIdentifierGregorian };
    let calendar = NSCalendar::initWithCalendarIdentifier(NSCalendar::alloc(), identifier);
    let mut words = vec![tag.map_or_else(|| tag_of(&locale), String::from)];
    let mut first_weekday = NSCalendar::currentCalendar().firstWeekday();
    if let Some(calendar) = calendar {
        calendar.setLocale(Some(&locale));
        if tag.is_some() {
            first_weekday = calendar.firstWeekday();
        }
        words.extend(texts(&calendar.standaloneMonthSymbols()));
        let mut days = texts(&calendar.shortStandaloneWeekdaySymbols());
        if !days.is_empty() {
            days.rotate_left(1);
        }
        words.extend(days);
    }
    let first_weekday = (first_weekday + 7 - MONDAY) % 7;
    let hour = NSString::from_str("j");
    let pattern = NSDateFormatter::dateFormatFromTemplate_options_locale(&hour, 0, Some(&locale));
    let uses_24_hours = pattern.is_none_or(|pattern| !pattern.to_string().contains('a'));
    (words, first_weekday as u8, uses_24_hours)
}

fn of_tag(tag: &str) -> Retained<NSLocale> {
    NSLocale::initWithLocaleIdentifier(NSLocale::alloc(), &NSString::from_str(tag))
}

// What the user chose apart, such as other digits, comes after an `@`.
fn tag_of(locale: &NSLocale) -> String {
    let identifier = locale.localeIdentifier().to_string();
    let tag = identifier.split('@').next().unwrap_or_default();
    tag.replace('_', "-")
}

fn texts(names: &NSArray<NSString>) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}
