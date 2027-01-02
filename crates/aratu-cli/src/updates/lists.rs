//! The list of the updates for a build, and who gets which of them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result, bail, ensure};
use aratu_patch::{List, Listed, Patch, SecretKeyOfApp};

use super::base::Base;
use super::{Asked, Settings, keys, settings_of};
use crate::command::run;
use crate::output::{status, warn};
use crate::project::Project;

const SECONDS: &str = "15";
const EVERYONE: u32 = 100;

pub(super) struct Folder<'a> {
    folder: PathBuf,
    settings: &'a Settings,
    secret: SecretKeyOfApp,
    list: List,
}

impl<'a> Folder<'a> {
    pub(super) fn open(
        project: &Project,
        settings: &'a Settings,
        folder: Option<&Path>,
        build: Vec<u8>,
    ) -> Result<Self> {
        let secret = keys::secret_of(project, settings)?;
        let folder = folder_for(project, folder);
        Ok(Self {
            list: last_list(settings, &folder, build)?,
            folder,
            settings,
            secret,
        })
    }

    pub(super) fn add(
        &mut self,
        mut patch: Patch,
        share: u32,
        is_urgent: bool,
    ) -> Result<(u32, usize)> {
        let last = self.list.patches.iter().map(|patch| patch.number).max();
        let number = last.unwrap_or(0) + 1;
        patch.number = number;
        self.list.patches.push(Listed {
            number,
            share: checked(share)?,
            is_withdrawn: false,
            is_urgent,
        });
        let packed = self.secret.pack(&patch);
        self.write(&List::name_of_patch(&self.list.build, number), &packed)?;
        self.write_list()?;
        if share == 0 {
            let who = "a phone where the app calls `updates::take_early(true)`, and no other";
            status("Shared", format!("with {who}"));
        }
        Ok((number, packed.len()))
    }

    fn change(&mut self, number: u32, change: impl FnOnce(&mut Listed)) -> Result<()> {
        let mut patches = self.list.patches.iter_mut();
        let Some(patch) = patches.find(|patch| patch.number == number) else {
            bail!("there is no update {number} for this build");
        };
        change(patch);
        self.write_list()
    }

    fn write_list(&mut self) -> Result<()> {
        let now = UNIX_EPOCH.elapsed()?.as_secs();
        self.list.made = now.max(self.list.made + 1);
        let text = self.list.sign(&self.secret);
        self.write(&List::name(&self.list.build), text.as_bytes())?;
        status("Next", format!("it goes to {}", self.settings.address));
        Ok(())
    }

    fn write(&self, name: &str, content: &[u8]) -> Result<()> {
        fs::create_dir_all(&self.folder)?;
        let file = self.folder.join(name);
        fs::write(&file, content).with_context(|| file.display().to_string())?;
        status("Written", file.display());
        Ok(())
    }
}

fn folder_for(project: &Project, chosen: Option<&Path>) -> PathBuf {
    chosen.map_or_else(|| project.folder.join("updates"), Into::into)
}

fn last_list(settings: &Settings, folder: &Path, build: Vec<u8>) -> Result<List> {
    let key = settings.key.parse()?;
    let name = List::name(&build);
    let here = fs::read_to_string(folder.join(&name)).ok();
    let there = at_the_address(settings, &name);
    let read = |text: String| {
        let list = List::open(&text, &key);
        list.context("the list of the updates is signed with another key")
    };
    let lists = [here, there].into_iter().flatten().map(read);
    let lists: Vec<List> = lists.collect::<Result<_>>()?;
    let last = lists.into_iter().max_by_key(|list| list.made);
    Ok(last.unwrap_or(List {
        build,
        ..List::default()
    }))
}

fn checked(share: u32) -> Result<u32> {
    ensure!(share <= EVERYONE, "{share} of a hundred apps are too many");
    Ok(share)
}

// The one that the apps see is the one to go on from, whoever wrote it.
fn at_the_address(settings: &Settings, name: &str) -> Option<String> {
    let address = settings.address.trim_end_matches('/');
    let address = address.replacen("//10.0.2.2", "//127.0.0.1", 1);
    let address = format!("{address}/{name}");
    let mut ask = Command::new("curl");
    ask.args(["--silent", "--location", "--max-time", SECONDS]);
    ask.args(["--write-out", "\n%{http_code}", &address]);
    let told = run(&mut ask).unwrap_or_default();
    let (text, code) = told.rsplit_once('\n').unwrap_or_default();
    match code {
        "200" => Some(text.to_owned()),
        "404" | "403" => None,
        _ => {
            warn(
                "No answer",
                format!("from {address}, so only the updates in the folder are known"),
            );
            None
        }
    }
}

pub(crate) fn tell(project: &Project, asked: &Asked<'_>) -> Result<()> {
    let settings = settings_of(project)?.context("the app takes no updates")?;
    let base = Base::find(project, asked.platform, asked.base)?;
    let list = last_list(settings, &folder_for(project, asked.folder), base.number()?)?;
    if list.patches.is_empty() {
        println!("there is no update for this build");
    }
    for patch in &list.patches {
        let Listed { number, share, .. } = patch;
        if patch.is_withdrawn {
            println!("{number}: withdrawn");
        } else {
            let at_once = if patch.is_urgent { ", at once" } else { "" };
            println!("{number}: for {share} of a hundred apps{at_once}");
        }
    }
    Ok(())
}

pub(crate) fn share(project: &Project, asked: &Asked<'_>, number: u32, share: u32) -> Result<()> {
    let share = checked(share)?;
    change(project, asked, number, |patch| patch.share = share)
}

pub(crate) fn withdraw(project: &Project, asked: &Asked<'_>, number: u32) -> Result<()> {
    change(project, asked, number, |patch| patch.is_withdrawn = true)
}

fn change(
    project: &Project,
    asked: &Asked<'_>,
    number: u32,
    change: impl FnOnce(&mut Listed),
) -> Result<()> {
    let settings = settings_of(project)?.context("the app takes no updates")?;
    let base = Base::find(project, asked.platform, asked.base)?;
    let mut folder = Folder::open(project, settings, asked.folder, base.number()?)?;
    folder.change(number, change)
}
