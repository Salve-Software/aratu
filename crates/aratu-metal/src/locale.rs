//! How dates are written in the language and region of the user.

use objc2::AnyThread;
use objc2_foundation::{
    NSArray, NSCalendar, NSCalendarIdentifierGregorian, NSDateFormatter, NSLocale, NSString,
};

const MONDAY: usize = 2;

/// Returns the language tag, the months and the days from Monday; the first day of a week, where
/// Monday is 0; and whether the clock has 24 hours.
pub fn read() -> (Vec<String>, u8, bool) {
    let locale = NSLocale::currentLocale();
    // SAFETY: Foundation exports it as an immutable string constant.
    let identifier = unsafe { NSCalendarIdentifierGregorian };
    let calendar = NSCalendar::initWithCalendarIdentifier(NSCalendar::alloc(), identifier);
    let mut words = vec![locale.localeIdentifier().to_string().replace('_', "-")];
    if let Some(calendar) = calendar {
        calendar.setLocale(Some(&locale));
        words.extend(texts(&calendar.standaloneMonthSymbols()));
        let mut days = texts(&calendar.shortStandaloneWeekdaySymbols());
        if !days.is_empty() {
            days.rotate_left(1);
        }
        words.extend(days);
    }
    let first_weekday = NSCalendar::currentCalendar().firstWeekday();
    let first_weekday = (first_weekday + 7 - MONDAY) % 7;
    let hour = NSString::from_str("j");
    let pattern = NSDateFormatter::dateFormatFromTemplate_options_locale(&hour, 0, Some(&locale));
    let uses_24_hours = pattern.is_none_or(|pattern| !pattern.to_string().contains('a'));
    (words, first_weekday as u8, uses_24_hours)
}

fn texts(names: &NSArray<NSString>) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}
