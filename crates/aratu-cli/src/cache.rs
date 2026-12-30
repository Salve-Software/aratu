//! Skips the steps whose files did not change.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};

pub(crate) fn remake(
    record: &Path,
    inputs: &[PathBuf],
    make: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let state = state_of(inputs)?;
    if fs::read_to_string(record).is_ok_and(|before| before == state) {
        return Ok(());
    }
    make()?;
    fs::write(record, state)?;
    Ok(())
}

// A folder is made anew also by another version of the tool, or when what it was told is another.
pub(crate) fn remake_folder(
    made: &Path,
    told: &str,
    inputs: &[PathBuf],
    make: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let record = made.with_extension("txt");
    let tool = state_of(&[std::env::current_exe()?])?;
    let state = format!("{told}\n{tool}{}", state_of(inputs)?);
    if made.exists() && fs::read_to_string(&record).is_ok_and(|before| before == state) {
        return Ok(());
    }
    if record.exists() {
        fs::remove_file(&record)?;
    }
    if made.exists() {
        fs::remove_dir_all(made)?;
    }
    fs::create_dir_all(made)?;
    make()?;
    fs::write(record, state)?;
    Ok(())
}

pub(crate) fn write_folder(folder: &Path, files: &BTreeMap<String, String>) -> Result<()> {
    let told = files
        .iter()
        .map(|(place, text)| format!("{place}\n{text}\n"));
    remake_folder(folder, &told.collect::<String>(), &[], || {
        for (place, text) in files {
            let file = folder.join(place);
            fs::create_dir_all(file.parent().unwrap_or(folder))?;
            fs::write(file, text)?;
        }
        Ok(())
    })
}

// For what is made each time, and is seldom another one.
pub(crate) fn write_if_changed(file: &Path, content: &[u8]) -> Result<()> {
    if fs::read(file).is_ok_and(|before| before == content) {
        return Ok(());
    }
    fs::write(file, content).with_context(|| file.display().to_string())
}

fn state_of(files: &[PathBuf]) -> Result<String> {
    let mut state = String::new();
    for file in files {
        let metadata = fs::metadata(file).with_context(|| file.display().to_string())?;
        let modified = metadata.modified()?.duration_since(UNIX_EPOCH)?;
        let (path, length) = (file.display(), metadata.len());
        writeln!(state, "{path} {length} {}", modified.as_nanos())?;
    }
    Ok(state)
}

pub(crate) fn files_in(directory: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    collect(directory, &mut files)?;
    files.sort();
    Ok(files)
}

fn collect(directory: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    let entries = fs::read_dir(directory).with_context(|| directory.display().to_string())?;
    for entry in entries {
        let entry = entry?;
        let is_hidden = entry.file_name().to_string_lossy().starts_with('.');
        let path = entry.path();
        if path.is_dir() {
            collect(&path, files)?;
        } else if !is_hidden {
            files.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_runs_again_only_when_its_files_change() {
        let directory = std::env::temp_dir().join(format!("aratu-cache-{}", std::process::id()));
        fs::create_dir_all(directory.join("inside")).expect("a directory");
        let (input, record) = (directory.join("inside/input"), directory.join("record"));
        fs::write(&input, "one").expect("an input");
        fs::write(directory.join(".hidden"), "").expect("a hidden file");
        let inputs = files_in(&directory).expect("the files");
        assert_eq!(inputs, std::slice::from_ref(&input));

        let mut runs = 0;
        for content in ["one", "one", "three"] {
            if content != "one" {
                fs::write(&input, content).expect("another input");
            }
            remake(&record, &inputs, || {
                runs += 1;
                Ok(())
            })
            .expect("a step that works");
        }
        assert_eq!(runs, 2);
        fs::remove_dir_all(directory).expect("the directory of this test");
    }
}
