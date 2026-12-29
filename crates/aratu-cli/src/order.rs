//! Links the library of an app with the functions that run side by side. Less of it is then read as
//! the app starts, and stays in memory (ADR-0079).

mod name;

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs};

use anyhow::{Context, Result};
use object::{Object, ObjectSymbol, SymbolKind};

use crate::cargo::Toolchain;
use name::{crates_in, readable, with_any_type_of_an_app};

const LINKER: &str = "ARATU_LINKER";
const ORDERED_BY: &str = "--ordered-by=";
const RAN_ON_ANDROID: &str = include_str!("order/android.txt");
const APPS: &str = "apps";
const CRATES: &str = "crates";
const IN_ORDER_AS_IT_WAS_MADE: &str = "starter";
const THE_APP: &str = "the app";
const PART_OF_MANY_FUNCTIONS: &str = "OUTLINED_FUNCTION_";

// Cargo runs this program as the linker, which reads the names and then runs the real one. It links
// again when an argument changed, so the list is told by one.
pub(crate) fn link_in_order(
    toolchain: &mut Toolchain,
    target: &str,
    linker: PathBuf,
) -> Result<()> {
    let own = env::current_exe()?.display().to_string();
    toolchain.config.extend([
        format!("target.{target}.linker={own:?}"),
        format!("target.{target}.rustflags=['-C', 'symbol-mangling-version=v0']"),
    ]);
    toolchain.environment.push((LINKER.into(), linker));
    let list = BuildHasherDefault::<DefaultHasher>::default().hash_one(RAN_ON_ANDROID);
    toolchain
        .link_arguments
        .push(format!("{ORDERED_BY}{list:x}"));
    Ok(())
}

pub(crate) fn linker() -> Option<OsString> {
    env::var_os(LINKER)
}

pub(crate) fn link(linker: &OsStr) -> Result<ExitCode> {
    let of_clang = |argument: &OsString| !argument.to_string_lossy().starts_with(ORDERED_BY);
    let arguments: Vec<OsString> = env::args_os().skip(1).filter(of_clang).collect();
    let mut linking = Command::new(linker);
    linking.args(&arguments);
    if let Some(library) = output_of(&arguments) {
        let functions = Order::read(RAN_ON_ANDROID).sort(functions_in(&arguments)?);
        let order = library.with_extension("order");
        fs::write(&order, functions.join("\n"))?;
        linking.arg(format!("-Wl,--symbol-ordering-file={}", order.display()));
        linking.arg("-Wl,--no-warn-symbol-ordering");
    }
    let status = linking
        .status()
        .with_context(|| linker.display().to_string())?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn output_of(arguments: &[OsString]) -> Option<&Path> {
    let at = arguments.iter().position(|argument| argument == "-o")?;
    arguments.get(at + 1).map(Path::new)
}

fn functions_in(arguments: &[OsString]) -> Result<Vec<String>> {
    let mut functions = Vec::new();
    for path in arguments.iter().map(Path::new) {
        if path.extension() != Some(OsStr::new("o")) {
            continue;
        }
        let bytes = fs::read(path).with_context(|| path.display().to_string())?;
        let object = object::File::parse(&*bytes)?;
        let own = object.symbols().filter(ObjectSymbol::is_definition);
        let own = own.filter(|symbol| symbol.kind() == SymbolKind::Text);
        functions.extend(own.filter_map(|symbol| Some(symbol.name().ok()?.to_owned())));
    }
    Ok(functions)
}

struct Order {
    known_crates: HashSet<String>,
    ranks: HashMap<String, usize>,
    rank_of_app: usize,
    not_of_rust: Vec<String>,
}

impl Order {
    fn read(text: &str) -> Self {
        let mut lines = text.lines();
        let mut words_after = |title: &str| {
            let line = lines.next().and_then(|line| line.strip_prefix(title));
            line.unwrap_or_default().split_whitespace()
        };
        let apps: HashSet<&str> = words_after(APPS).collect();
        let known_crates = words_after(CRATES).map(str::to_owned).collect();
        words_after(IN_ORDER_AS_IT_WAS_MADE).for_each(drop);
        let mut order = Self {
            known_crates,
            ranks: HashMap::new(),
            rank_of_app: usize::MAX,
            not_of_rust: Vec::new(),
        };
        for (rank, line) in lines.enumerate() {
            if line == THE_APP {
                order.rank_of_app = rank;
                continue;
            }
            let name = readable(line);
            if name == line {
                order.not_of_rust.push(name.clone());
            }
            let name = with_any_type_of_an_app(&name, |name| apps.contains(name));
            order.ranks.entry(name).or_insert(rank);
        }
        order
    }

    fn rank(&self, symbol: &str) -> Option<usize> {
        if symbol.starts_with(PART_OF_MANY_FUNCTIONS) {
            return Some(self.rank_of_app);
        }
        let is_of_app = |name: &str| !self.known_crates.contains(name);
        let name = with_any_type_of_an_app(&readable(symbol), is_of_app);
        let own = || crates_in(&name).any(is_of_app) || name.contains("<*>");
        let rank = self.ranks.get(&name).copied();
        rank.or_else(|| own().then_some(self.rank_of_app))
    }

    // Those that are not of Rust may come from a library, which is not read.
    fn sort(&self, mut functions: Vec<String>) -> Vec<String> {
        functions.extend_from_slice(&self.not_of_rust);
        functions.retain(|function| self.rank(function).is_some());
        functions.sort_by_cached_key(|function| (self.rank(function), function.clone()));
        functions.dedup();
        functions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "_RNvNtCs6YvSDYEE77W_3std4time3now";
    const SLEEP: &str = "_RNvNtCs6YvSDYEE77W_3std6thread5sleep";
    const NEVER_RAN: &str = "_RNvNtCs6YvSDYEE77W_3std6thread4park";
    const OF_THE_APP: &str = "_RNvCs1234567890a_5notes3run";

    fn sort(order: &str, functions: &[&str]) -> Vec<String> {
        let functions = functions.iter().map(|name| (*name).to_owned());
        Order::read(order).sort(functions.collect())
    }

    #[test]
    fn what_ran_comes_first_and_then_the_app() {
        let order = format!("apps mail\ncrates std\nstarter 2\n{SLEEP}\nthe app\n{NOW}\n");
        let functions = [NOW, OF_THE_APP, NEVER_RAN, SLEEP];
        assert_eq!(sort(&order, &functions), [SLEEP, OF_THE_APP, NOW]);
    }

    #[test]
    fn a_function_ran_also_if_it_is_of_another_build() {
        let order = format!("apps mail\ncrates std\nstarter 1\n{NOW}\nthe app\n");
        let of_another_build = NOW.replace("Cs6YvSDYEE77W_", "Cs1234567890a_");
        assert_eq!(sort(&order, &[&of_another_build]), [of_another_build]);
    }

    #[test]
    fn a_function_of_c_is_asked_for_by_its_name() {
        let order = "apps mail\ncrates std\nstarter 1\n__aarch64_ldadd4_relax\nthe app\n";
        assert_eq!(sort(order, &[]), ["__aarch64_ldadd4_relax"]);
        assert_eq!(
            sort(order, &["__aarch64_ldadd4_relax"]),
            ["__aarch64_ldadd4_relax"]
        );
    }

    #[test]
    fn the_functions_that_ran_on_android_are_known_with_their_crates() {
        let order = Order::read(RAN_ON_ANDROID);
        assert!(order.ranks.len() > 500, "{}", order.ranks.len());
        assert!(order.rank_of_app < order.ranks.len() * 2);
        for name in ["aratu_ui", "aratu_text", "aratu_raster", "core", "std"] {
            assert!(order.known_crates.contains(name), "{name}");
        }
        assert!(!order.known_crates.contains("mail"));
    }
}
