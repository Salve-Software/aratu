//! Lines of the code of the app, to show what a finding is about, as a compiler does.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::sync::{Arc, Mutex, PoisonError};

use crate::finding::Place;

const LONGEST_LINE: usize = 100;

static READ: Mutex<BTreeMap<String, Option<Arc<str>>>> = Mutex::new(BTreeMap::new());

// The compiler tells files from the root of the workspace, and a test runs in the folder of its package.
fn find(file: &str) -> Option<Arc<str>> {
    let folder = env::current_dir().ok()?;
    let mut paths = folder.ancestors().map(|folder| folder.join(file));
    paths.find_map(|path| fs::read_to_string(path).ok().map(Arc::from))
}

fn read(file: &str) -> Option<Arc<str>> {
    let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = read.get(file) {
        return known.clone();
    }
    let code = find(file);
    read.insert(file.to_owned(), code.clone());
    code
}

pub(crate) fn line_has(place: &Place, text: &str) -> bool {
    let code = read(&place.file);
    let line = code
        .iter()
        .flat_map(|code| code.lines())
        .nth(place.line as usize - 1);
    line.is_some_and(|line| line.contains(&format!("{text:?}")))
}

pub(crate) fn shown(place: &Place) -> Option<String> {
    let code = read(&place.file)?;
    let line = code.lines().nth(place.line as usize - 1)?;
    let start = line.char_indices().nth(place.column as usize - 1)?.0;
    let is_of_name = |letter: char| letter.is_alphanumeric() || letter == '_';
    let name = line[start..]
        .chars()
        .take_while(|letter| is_of_name(*letter));
    let marks = "^".repeat(name.count().max(1));
    let indent = line.len() - line.trim_start().len();
    let before = " ".repeat(line[indent..start.max(indent)].chars().count());
    let code: String = line.trim().chars().take(LONGEST_LINE).collect();
    let (number, gutter) = (place.line, " ".repeat(place.line.to_string().len()));
    Some(format!(
        "{gutter} |\n{number} | {code}\n{gutter} | {before}{marks}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here(line: u32, column: u32) -> Place {
        Place {
            file: file!().into(),
            line,
            column,
        }
    }

    #[test]
    fn a_line_is_shown_with_what_is_meant_under_it() {
        let shown = shown(&here(1, 11)).expect("the first line of this file");
        let lines: Vec<&str> = shown.lines().collect();
        assert!(lines[1].starts_with("1 | //! Lines of the code"), "{shown}");
        assert_eq!(lines[2], "  |           ^^");
        assert_eq!(super::shown(&here(100_000, 1)), None);
    }
}
