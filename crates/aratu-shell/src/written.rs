//! How the system writes days and numbers, where it does not tell: Linux and Windows.

/// Returns the language of the C library, which has names such as `pt_BR.UTF-8`, and `C` for none.
pub fn tags_of_user() -> Option<Vec<String>> {
    let names = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter();
    let mut set = names.filter_map(|name| std::env::var(name).ok());
    set.find_map(|name| tag_of(&name)).map(|tag| vec![tag])
}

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
}
