//! How the system writes days and numbers, where it does not tell: Linux and Windows.

use std::path::PathBuf;

/// Returns the language of the C library, which has names such as `pt_BR.UTF-8`, and `C` for none.
pub fn tags_of_user() -> Option<Vec<String>> {
    let names = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter();
    let mut set = names.filter_map(|name| std::env::var(name).ok());
    set.find_map(|name| tag_of(&name)).map(|tag| vec![tag])
}

/// Returns the name of the zone by which the C library goes: that of `TZ`, or of the file that is the clock of
/// the computer. Windows has names of its own.
pub fn time_zone() -> Option<String> {
    let said = std::env::var("TZ").ok();
    let said = said.filter(|zone| cfg!(unix) && !zone.is_empty());
    let link = || std::fs::read_link("/etc/localtime").ok();
    zone_of(said.map(PathBuf::from).or_else(link)?.to_str()?)
}

pub fn watch_clocks(_: fn()) {}

pub fn read(_: Option<&str>) -> Option<(Vec<String>, u8, bool)> {
    None
}

pub fn date_pattern(_: &str, _: Option<&str>) -> Option<String> {
    None
}

pub fn date_names(_: &str, _: Option<&str>) -> Option<Vec<String>> {
    None
}

pub fn number(_: f64, _: Option<u8>, _: &str, _: Option<&str>) -> Option<String> {
    None
}

pub fn relative_time(_: i32, _: &str, _: Option<&str>) -> Option<String> {
    None
}

// Of `:America/Sao_Paulo` or `/usr/share/zoneinfo/America/Sao_Paulo`. A rule such as `<-03>3` has no name.
fn zone_of(path: &str) -> Option<String> {
    let name = path.rsplit("zoneinfo/").next()?.trim_start_matches(':');
    let is_name =
        name.starts_with(|first: char| first.is_ascii_alphabetic()) && !name.contains(',');
    is_name.then(|| name.into())
}

fn tag_of(name: &str) -> Option<String> {
    let name = name.split(['.', '@']).next().unwrap_or_default();
    let is_language = !matches!(name, "" | "C" | "POSIX");
    is_language.then(|| name.replace('_', "-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_the_c_library_becomes_a_tag() {
        let tags = ["pt_BR.UTF-8", "de_AT@euro", "C.UTF-8", "POSIX", ""].map(tag_of);
        let expected = [Some("pt-BR"), Some("de-AT"), None, None, None];
        assert_eq!(tags, expected.map(|tag| tag.map(String::from)));
    }

    #[test]
    fn a_time_zone_has_the_name_of_its_file() {
        let file = "/usr/share/zoneinfo/America/Sao_Paulo";
        for path in ["America/Sao_Paulo", ":America/Sao_Paulo", file] {
            assert_eq!(zone_of(path).as_deref(), Some("America/Sao_Paulo"));
        }
        for rule in ["<-03>3", "CET-1CEST,M3.5.0,M10.5.0/3", "/etc/clock"] {
            assert_eq!(zone_of(rule), None, "{rule}");
        }
    }
}
