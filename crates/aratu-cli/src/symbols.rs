//! Puts the names of functions in the report of a crash, from the symbols of the build.

mod report;

use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::{env, fs};

use addr2line::{Loader, demangle_auto};
use anyhow::{Context, Result, anyhow, bail};
use cargo_metadata::MetadataCommand;
use object::{Object, ObjectSegment, ReadCache};

use crate::cache::files_in;
use crate::output::warn;
use crate::project::Project;
use report::Place;

const EXTENSION: &str = "symbols";
const APPLE_EXTENSION: &str = "dSYM";

pub(crate) fn directory_for(project: &Project, results: &Path) -> PathBuf {
    results.join(format!("{}.{EXTENSION}", project.package))
}

pub(crate) fn symbolicate(report: &Path, symbols: &[PathBuf]) -> Result<()> {
    let text = fs::read_to_string(report).with_context(|| report.display().to_string())?;
    let mut directories = symbols.to_vec();
    if directories.is_empty() {
        directories = left_by_builds()?;
    }
    let files = SymbolFile::find(&directories)?;
    let mut has_names = false;
    for line in report::read(&text)? {
        let place = line.place.as_ref();
        let file = place.and_then(|place| files.iter().find(|file| file.is_of(place)));
        let functions = place.zip(file).map(|(place, file)| {
            let functions = functions_at(file.symbols()?, file.base + place.offset);
            Ok::<_, anyhow::Error>((place.frame, functions))
        });
        match functions.transpose()? {
            Some((frame, functions)) if !functions.is_empty() => {
                has_names = true;
                for (depth, function) in functions.iter().enumerate() {
                    let number = if depth == 0 {
                        format!("#{frame:02}")
                    } else {
                        String::new()
                    };
                    println!("{number:>6} {function}");
                }
            }
            _ => println!("{}", line.text),
        }
    }
    if !has_names {
        warn(
            "No names",
            "these symbols are not of the build that crashed, or it crashed outside of the app",
        );
    }
    Ok(())
}

fn left_by_builds() -> Result<Vec<PathBuf>> {
    let metadata = MetadataCommand::new().no_deps().exec();
    let target = metadata.context("choose the symbols with --symbols")?;
    let target = target.target_directory.into_std_path_buf();
    let mut found = Vec::new();
    let mut inside = vec![(target, 3)];
    while let Some((directory, depth)) = inside.pop() {
        for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
            let path = entry.path();
            let extension = path.extension().unwrap_or_default();
            if extension == EXTENSION || extension == APPLE_EXTENSION {
                found.push(path);
            } else if depth > 1 && path.is_dir() {
                inside.push((path, depth - 1));
            }
        }
    }
    Ok(found)
}

struct SymbolFile {
    file: PathBuf,
    image: String,
    build: Option<Vec<u8>>,
    base: u64,
    symbols: OnceCell<Loader>,
}

impl SymbolFile {
    fn find(directories: &[PathBuf]) -> Result<Vec<Self>> {
        let mut found = Vec::new();
        for directory in directories {
            let files = if directory.is_dir() {
                files_in(directory)?
            } else {
                vec![directory.clone()]
            };
            for file in files {
                found.extend(Self::open(&file).with_context(|| file.display().to_string())?);
            }
        }
        if found.is_empty() {
            bail!("no symbols: build the app with `aratu build`, or choose them with --symbols");
        }
        Ok(found)
    }

    // There can be many large ones, of which a report needs a few.
    fn open(file: &Path) -> Result<Option<Self>> {
        let read = ReadCache::new(fs::File::open(file)?);
        let Ok(object) = object::File::parse(&read) else {
            return Ok(None);
        };
        let build = object.build_id()?.map(<[u8]>::to_vec);
        let build = build.or(object.mach_uuid()?.map(Vec::from));
        let mut segments = object.segments();
        let text = segments.find(|segment| segment.name() == Ok(Some("__TEXT")));
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        Ok(Some(Self {
            file: file.to_owned(),
            image: name.strip_suffix(".dbg").unwrap_or(&name).to_owned(),
            build,
            base: text.map_or(0, |text| text.address()),
            symbols: OnceCell::new(),
        }))
    }

    fn symbols(&self) -> Result<&Loader> {
        if let Some(symbols) = self.symbols.get() {
            return Ok(symbols);
        }
        let symbols = Loader::new(&self.file).map_err(|error| anyhow!("{error}"));
        let symbols = symbols.with_context(|| self.file.display().to_string())?;
        Ok(self.symbols.get_or_init(|| symbols))
    }

    fn is_of(&self, place: &Place) -> bool {
        match &place.build_id {
            Some(told) => self
                .build
                .as_deref()
                .is_some_and(|build| is_written(build, told)),
            None => self.image == place.image,
        }
    }
}

fn is_written(build: &[u8], digits: &str) -> bool {
    let digits: String = digits.chars().filter(|digit| *digit != '-').collect();
    let pairs = digits.as_bytes().chunks(2);
    let bytes = pairs.map(|pair| match pair {
        [_, _] => u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok(),
        _ => None,
    });
    bytes.eq(build.iter().copied().map(Some))
}

fn functions_at(symbols: &Loader, address: u64) -> Vec<String> {
    let symbol = symbols.find_symbol(address);
    let symbol = symbol.map(|name| demangle_auto(name.into(), None).into_owned());
    let mut functions: Vec<(String, String)> = Vec::new();
    if let Ok(mut frames) = symbols.find_frames(address) {
        while let Ok(Some(frame)) = frames.next() {
            let name = frame
                .function
                .as_ref()
                .and_then(|name| name.demangle().ok());
            let line = frame.location.and_then(|location| {
                let line = location.line?;
                Some(format!("  {}:{line}", short_path(location.file?)))
            });
            let name = name.map_or_else(String::new, |name| without_types(&name).to_owned());
            functions.push((name, line.unwrap_or_default()));
        }
    }
    match (functions.last_mut(), symbol) {
        (Some((outermost, _)), Some(symbol)) => *outermost = symbol,
        (None, Some(symbol)) => functions.push((symbol, String::new())),
        _ => {}
    }
    functions
        .into_iter()
        .map(|(name, line)| name + &line)
        .collect()
}

fn without_types(name: &str) -> &str {
    let end = name.find('<').filter(|at| *at > 0);
    &name[..end.unwrap_or(name.len())]
}

fn short_path(path: &str) -> &str {
    const LIBRARY: &str = "/library/";
    const REGISTRY: &str = "/registry/src/";
    if let Some(at) = path.find(LIBRARY).filter(|_| path.contains("rust")) {
        return &path[at + 1..];
    }
    if let Some((_, inside)) = path.split_once(REGISTRY) {
        return inside
            .split_once('/')
            .map_or(inside, |(_, package)| package);
    }
    let here = env::current_dir().unwrap_or_default();
    let inside = Path::new(path).strip_prefix(here).ok();
    inside.and_then(Path::to_str).unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use object::ObjectSymbol;

    use super::*;

    #[test]
    fn a_build_is_the_same_as_each_system_writes_it() {
        let build = [0x0f, 0x1c, 0xab, 0x00];
        for same in ["0f1cab00", "0F1C-AB00"] {
            assert!(is_written(&build, same), "{same}");
        }
        for other in ["0f1cab", "0f1cab01", "0f1cab0", "not hexadecimal", ""] {
            assert!(!is_written(&build, other), "{other}");
        }
    }

    #[test]
    fn a_function_is_told_without_its_types_and_without_the_folders_of_the_tools() {
        assert_eq!(without_types("fold<u32, core::ops::Range<u32>>"), "fold");
        assert_eq!(
            without_types("<Price as Display>::fmt"),
            "<Price as Display>::fmt"
        );
        for (path, short) in [
            (
                "/rustc/5980/library/std/src/process.rs",
                "library/std/src/process.rs",
            ),
            (
                "/me/.cargo/registry/src/index-1/png-0.18.1/src/lib.rs",
                "png-0.18.1/src/lib.rs",
            ),
            (
                "/me/shopping/src/library/books.rs",
                "/me/shopping/src/library/books.rs",
            ),
        ] {
            assert_eq!(short_path(path), short);
        }
    }

    #[inline(never)]
    fn landmark(number: u64) -> u64 {
        std::hint::black_box(number)
    }

    #[test]
    fn an_address_in_an_executable_has_the_name_of_its_function() {
        assert_eq!(landmark(7), 7);
        let executable = std::env::current_exe().expect("this test");
        let bytes = fs::read(&executable).expect("its bytes");
        let object = object::File::parse(&*bytes).expect("an executable");
        let is_landmark = |symbol: &object::Symbol<'_, '_>| {
            let name = symbol.name().unwrap_or_default();
            name.contains("landmark") && symbol.is_definition()
        };
        let symbol = object.symbols().find(is_landmark).expect("the landmark");

        let files = SymbolFile::find(&[executable]).expect("the symbols of this test");
        let symbols = files[0].symbols().expect("its functions");
        let names = functions_at(symbols, symbol.address() + 4);
        let has_it = |name: &String| name.contains("landmark");
        assert!(names.iter().any(has_it), "{names:?}");
    }
}
