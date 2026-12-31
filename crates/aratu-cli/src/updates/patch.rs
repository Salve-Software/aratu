//! Makes an update of what changed in an app since a build of it.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use aratu_patch::make::{Entrances, Made, exports_of, make};

use super::base::{Base, folder_of};
use super::lists::Folder;
use super::{Asked, Kind, natives, parts, settings_of, trial};
use crate::build;
use crate::output::{status, warn};
use crate::project::Project;
use crate::symbols;

const MAIN: &str = "_main";
const WHILE_OPEN: [&str; 2] = ["_aratu_run", "aratu_run"];
const FIRST_ON_APPLE: &str = "_aratu_main";
const FIRST_ON_ANDROID: &str = "JNI_OnLoad";
const TOLD_TO_UPDATES: [&str; 2] = ["_ARATU_BEGAN", "ARATU_BEGAN"];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Given {
    pub(crate) share: u32,
    pub(crate) is_tested: bool,
    pub(crate) is_urgent: bool,
}

pub(crate) fn make_update(project: &Project, asked: &Asked<'_>, given: Given) -> Result<()> {
    let settings = settings_of(project)?.context("the app takes no updates")?;
    let base = Base::find(project, asked.platform, asked.base)?;
    base.check(project)?;
    let mut folder = Folder::open(project, settings, asked.folder, base.number()?)?;
    if given.is_tested {
        test(project, &base)?;
    }
    let kind = Kind {
        platform: asked.platform,
        to: base.destination(),
        profile: &base.about.profile,
    };
    let place = folder_of(project).join("build").join(kind.made_for());
    fs::create_dir_all(&place)?;
    let result = build::build_in(Some(&place), project, kind)?;
    let now = Base::of_build(project, kind, &result)?;
    tell_what_stays(&base, &now)?;
    let made = compare(project, [&base, &now], &result, given.is_urgent)?;
    let (changed, count) = (made.changed.len(), made.functions.len());
    let needs_a_start = made.patch.needs_a_start;
    if made.patch.roots.is_empty() {
        status("Nothing", "changed in the code of the app");
        return Ok(());
    }
    let told = "parts of the app, which does the same with the update as the new build";
    status("Proved", format!("{} {told}", made.proven));
    let is_urgent = given.is_urgent && !needs_a_start;
    let (number, size) = folder.add(made.patch, given.share, is_urgent)?;
    keep_symbols(project, &base, &place, number)?;
    let told = format!(
        "{changed} of {} functions, and {} lead to them: {} KB",
        made.all,
        count - changed,
        size.div_ceil(1024)
    );
    status("Changed", told);
    let is_same_framework = base.about.framework == now.about.framework;
    tell_when(given.is_urgent, needs_a_start, is_same_framework);
    Ok(())
}

fn tell_when(is_urgent: bool, needs_a_start: bool, is_same_framework: bool) {
    let why = if is_same_framework {
        "the app has variables of its own that only a start makes anew"
    } else {
        "it changes Aratu itself"
    };
    let later = format!("from the next start of an app on, as {why}");
    match (is_urgent, needs_a_start) {
        (true, true) => warn("Not at once", later),
        (true, false) => status("Taken", "at once, also by an app that is open"),
        (false, true) => status("Taken", later),
        (false, false) => {
            let told = "from the next start of an app on, or as it calls `updates::apply_now()`";
            status("Taken", told);
        }
    }
}

fn test(project: &Project, base: &Base) -> Result<()> {
    let kept_before = base.on_a_phone.as_deref();
    if kept_before.is_none() {
        let told = "what the app of the store keeps on a phone, as its build does not tell it";
        warn("Unknown", told);
    }
    let trial = trial::run(project, kept_before.unwrap_or_default())?;
    let trial = trial.context(
        "the tests of the app do not pass, so nobody gets this update. `--no-tests` makes it without them",
    )?;
    ensure!(
        trial.problems.is_empty(),
        "this does not get on with what the app keeps on a phone:\n    {}\n\
         A field that is new needs `#[serde(default)]`, and one that the store has stays. `--no-tests` makes \
         the update in any case",
        trial.problems.join("\n    ")
    );
    Ok(())
}

// A crash in a function of this update is told by its place in the build that was made for it.
fn keep_symbols(project: &Project, base: &Base, place: &Path, number: u32) -> Result<()> {
    let kept = base.file_beside_others(project, &format!("{number}.symbols"))?;
    if kept.exists() {
        fs::remove_dir_all(&kept)?;
    }
    fs::rename(symbols::directory_for(project, place), kept)?;
    Ok(())
}

fn tell_what_stays(base: &Base, now: &Base) -> Result<()> {
    let differing = parts::differing(&base.about.parts, &now.about.parts);
    ensure!(
        differing.for_the_store.is_empty(),
        "this needs another version in the store, as {} changed",
        differing.for_the_store.join(", ")
    );
    if !differing.left_out.is_empty() {
        let told = differing.left_out.join(", ");
        warn("Stays", format!("{told}: as in the store"));
    }
    Ok(())
}

fn compare(
    project: &Project,
    [base, now]: [&Base; 2],
    result: &Path,
    is_urgent: bool,
) -> Result<Made> {
    let (before, after) = (base.build(), now.build());
    let exports = exports_of(after.program)?;
    let mut roots: Vec<&str> = exports.iter().map(String::as_str).collect();
    roots.retain(|name| natives::is_one(name));
    roots.push(MAIN);
    roots.extend(WHILE_OPEN);
    let own: Vec<&str> = project.own_crates.iter().map(String::as_str).collect();
    let is_same_framework = base.about.framework == now.about.framework;
    let entrances = Entrances {
        roots: &roots,
        stay: &[FIRST_ON_APPLE, FIRST_ON_ANDROID],
        shared: &TOLD_TO_UPDATES,
        own: &own,
        is_for_open_apps: is_urgent && is_same_framework,
    };
    let mut made = make(&before, &after, entrances)?;
    made.patch.needs_a_start |= !is_same_framework;
    let classes = result.with_file_name(format!("{}-apk/classes", project.package));
    for root in &mut made.patch.roots {
        if natives::is_one(&root.name) {
            root.name = natives::told_to_java(&root.name, &classes)?;
        }
    }
    Ok(made)
}
