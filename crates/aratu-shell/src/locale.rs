use std::time::{SystemTime, UNIX_EPOCH};

/// How dates and times are written in the language and region of the user, or in those of a tag, as
/// `Locale::from("pt-BR")`. On Linux and Windows they are in English.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locale {
    /// The language and the region, such as `pt-BR`.
    pub tag: String,
    /// The names of the months, as over a calendar.
    pub months: [String; 12],
    /// The short names of the days of the week, from Monday.
    pub weekdays: [String; 7],
    /// The day a week starts with, where Monday is 0.
    pub first_weekday: u8,
    pub uses_24_hours: bool,
}

impl Default for Locale {
    fn default() -> Self {
        let months = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        let weekdays = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        Self {
            tag: "en".into(),
            months: months.map(String::from),
            weekdays: weekdays.map(String::from),
            first_weekday: 0,
            uses_24_hours: true,
        }
    }
}

/// The date and the time on the clock of the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    /// From 1 to 12.
    pub month: u8,
    /// From 1 to 31.
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

#[cfg(any(target_vendor = "apple", target_os = "android", test))]
fn from_parts(words: Vec<String>, first_weekday: u8, uses_24_hours: bool) -> Option<Locale> {
    let mut words = words.into_iter();
    let tag = words.next()?;
    let months: Vec<String> = words.by_ref().take(12).collect();
    let weekdays: Vec<String> = words.collect();
    Some(Locale {
        tag,
        months: months.try_into().ok()?,
        weekdays: weekdays.try_into().ok()?,
        first_weekday: first_weekday % 7,
        uses_24_hours,
    })
}

/// Reads the locale of the user from the system. Linux and Windows have only the default one, in
/// English.
pub fn locale() -> Locale {
    read(None).unwrap_or_default()
}

impl From<&str> for Locale {
    fn from(tag: &str) -> Self {
        read(Some(tag)).unwrap_or_else(|| Self {
            tag: tag.into(),
            ..Self::default()
        })
    }
}

#[cfg_attr(
    not(any(target_vendor = "apple", target_os = "android")),
    expect(unused_variables, reason = "no other system tells")
)]
fn read(tag: Option<&str>) -> Option<Locale> {
    #[cfg(target_vendor = "apple")]
    let system = Some(aratu_metal::locale::read(tag));
    #[cfg(target_os = "android")]
    let system = aratu_android::locale::read(tag);
    #[cfg(any(target_vendor = "apple", target_os = "android"))]
    return system.and_then(|(words, first, is_24)| from_parts(words, first, is_24));
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    None
}

/// Returns the languages that the user reads, the first one first, as `pt-BR`.
pub fn languages_of_user() -> Vec<String> {
    #[cfg(target_vendor = "apple")]
    let languages = aratu_metal::locale::languages();
    #[cfg(target_os = "android")]
    let languages = aratu_android::locale::languages().unwrap_or_default();
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    let languages = {
        let named = ["LC_ALL", "LC_MESSAGES", "LANG"];
        let set = named.map(|name| std::env::var(name).unwrap_or_default());
        set.iter()
            .find_map(|name| tag_of(name))
            .into_iter()
            .collect()
    };
    languages
}

// The C library has names such as `pt_BR.UTF-8`, and `C` for none.
#[cfg(any(not(any(target_vendor = "apple", target_os = "android")), test))]
fn tag_of(name: &str) -> Option<String> {
    let name = name.split(['.', '@']).next().unwrap_or_default();
    let is_language = !matches!(name, "" | "C" | "POSIX");
    is_language.then(|| name.replace('_', "-"))
}

/// Reads the clock of the system, in the time zone of the user. Windows gives it in UTC.
pub fn local_time() -> LocalTime {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    time_at(now.unwrap_or_default().as_secs())
}

/// Returns how many seconds the clock of the user is ahead of UTC at a moment, which is in seconds since
/// 1970. On Windows it is as in UTC.
pub fn utc_offset_at(seconds: i64) -> i32 {
    offset_at(seconds)
}

#[cfg(unix)]
fn offset_at(seconds: i64) -> i32 {
    clock_at(seconds as libc::time_t).tm_gmtoff as i32
}

#[cfg(not(unix))]
fn offset_at(_seconds: i64) -> i32 {
    0
}

#[cfg(unix)]
#[expect(unsafe_code, reason = "the time zone is in the C library")]
fn clock_at(seconds: libc::time_t) -> libc::tm {
    // SAFETY: zeros are a valid `tm`, and both pointers are valid during the call.
    unsafe {
        let mut time: libc::tm = std::mem::zeroed();
        libc::localtime_r(&raw const seconds, &raw mut time);
        time
    }
}

#[cfg(unix)]
fn time_at(seconds: u64) -> LocalTime {
    let time = clock_at(seconds as libc::time_t);
    LocalTime {
        year: time.tm_year + 1_900,
        month: time.tm_mon as u8 + 1,
        day: time.tm_mday as u8,
        hour: time.tm_hour as u8,
        minute: time.tm_min as u8,
        second: time.tm_sec as u8,
    }
}

// From March 1 of the year 0 to January 1 of 1970.
#[cfg(not(unix))]
const DAYS_FROM_YEAR_0: u64 = 719_468;

#[cfg(not(unix))]
fn time_at(seconds: u64) -> LocalTime {
    let (days, seconds) = (seconds / 86_400, seconds % 86_400);
    let days = days + DAYS_FROM_YEAR_0;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let year = era * 400 + year + u64::from(month >= 10);
    LocalTime {
        year: year as i32,
        month: ((month + 2) % 12 + 1) as u8,
        day: (day - (153 * month + 2) / 5 + 1) as u8,
        hour: (seconds / 3_600) as u8,
        minute: (seconds / 60 % 60) as u8,
        second: (seconds % 60) as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_has_every_month_and_day() {
        let locale = locale();
        assert!(!locale.tag.is_empty());
        let names = locale.months.iter().chain(&locale.weekdays);
        assert!(names.clone().all(|name| !name.is_empty()), "{locale:?}");
        assert!(locale.first_weekday < 7);
    }

    #[test]
    fn a_locale_is_made_of_a_tag() {
        let portuguese = Locale::from("pt-BR");
        assert_eq!(portuguese.tag, "pt-BR");
        if cfg!(target_vendor = "apple") {
            assert_eq!(portuguese.months[0], "janeiro");
            assert_eq!(
                (portuguese.first_weekday, portuguese.uses_24_hours),
                (6, true)
            );
            assert!(!Locale::from("en-US").uses_24_hours);
        }
    }

    #[test]
    fn the_name_of_the_c_library_becomes_a_tag() {
        let tags = ["pt_BR.UTF-8", "de_AT@euro", "C.UTF-8", "POSIX", ""].map(tag_of);
        let expected = [Some("pt-BR"), Some("de-AT"), None, None, None];
        assert_eq!(tags, expected.map(|tag| tag.map(String::from)));
        assert!(languages_of_user().iter().all(|tag| !tag.is_empty()));
    }

    #[test]
    fn a_list_without_all_the_names_is_no_locale() {
        let words = |count: usize| (0..count).map(|at| at.to_string()).collect::<Vec<_>>();
        let whole = from_parts(words(20), 6, true).expect("a locale");
        assert_eq!((&*whole.months[0], &*whole.weekdays[6]), ("1", "19"));
        assert_eq!(from_parts(words(19), 6, true), None);
        assert_eq!(from_parts(Vec::new(), 0, true), None);
    }

    #[test]
    fn the_local_time_is_less_than_a_day_from_the_universal_one() {
        let noon = 1_798_632_000;
        let time = time_at(noon);
        assert_eq!((time.year, time.month, time.minute % 15), (2026, 12, 0));
        assert!((29..=31).contains(&time.day), "{time:?}");
    }
}
