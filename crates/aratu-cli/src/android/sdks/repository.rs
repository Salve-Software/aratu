//! The repositories of Maven, and what was taken from them, which is kept for all apps.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use super::gradle;
use super::metadata::{Artifact, Needs, Release};
use super::pom::{Pom, has_module};
use super::version::Version;
use crate::android::xml::Element;
use crate::command::run_while_it_gets_on;

const GOOGLE: &str = "https://dl.google.com/android/maven2";
const CENTRAL: &str = "https://repo.maven.apache.org/maven2";
const GROUPS_OF_GOOGLE: [&str; 4] = [
    "androidx.",
    "com.android.",
    "com.google.android.",
    "com.google.firebase",
];
// One that sends nothing for 30 seconds is given up. A `curl` that does not see to that has a minute.
const HOW_TO_ASK: &str = "--silent --fail --location --create-dirs --connect-timeout 20 --speed-limit 1 --speed-time 30 --parallel --parallel-max 16";
const PATIENCE: Duration = Duration::from_mins(1);
const MOST_TIMES: u32 = 3;
const BETWEEN_TIMES: Duration = Duration::from_millis(500);
const WHAT_TO_TELL: &str = "%{exitcode} %{http_code} %{filename_effective}\n";
const NOT_THERE: [&str; 2] = ["403", "404"];
const NO_ANSWER: &str = "000";
const KOTLIN: &str = "org.jetbrains.kotlin";
const KOTLIN_HAS_BOTH: &str = "1.8.0";

pub(super) struct Repository {
    folder: PathBuf,
    others: Vec<String>,
    poms: BTreeMap<Release, Pom>,
}

pub(super) fn place_of(release: &Release, name: &str) -> String {
    let group = release.artifact.group.replace('.', "/");
    format!(
        "{group}/{}/{}/{name}",
        release.artifact.name, release.version
    )
}

fn versions_of(artifact: &Artifact) -> String {
    let group = artifact.group.replace('.', "/");
    format!("{group}/{}/maven-metadata.xml", artifact.name)
}

fn versions_in(listed: &str) -> Result<Vec<Version>> {
    let metadata = Element::read(listed)?;
    let versions = metadata
        .child("versioning")
        .and_then(|it| it.child("versions"));
    let versions = versions
        .into_iter()
        .flat_map(|it| it.children_named("version"));
    Ok(versions.filter_map(|it| Version::read(&it.text)).collect())
}

fn described_by(release: &Release, ending: &str) -> String {
    let name = format!("{}-{}.{ending}", release.artifact.name, release.version);
    place_of(release, &name)
}

impl Repository {
    pub(super) fn new(folder: PathBuf, others: Vec<String>) -> Self {
        Self {
            folder,
            others,
            poms: BTreeMap::new(),
        }
    }

    pub(super) fn file(&self, place: &str) -> PathBuf {
        self.folder.join(place)
    }

    // What no repository has is left out.
    pub(super) fn bring(&self, places: &[String]) -> Result<()> {
        let is_missing = |place: &&String| !self.file(place).exists();
        let missing: Vec<&String> = places.iter().filter(is_missing).collect();
        let is_of_google = |place: &&&String| {
            let group = place.replace('/', ".");
            GROUPS_OF_GOOGLE
                .iter()
                .any(|start| group.starts_with(start))
        };
        let (of_google, others): (Vec<&String>, Vec<&String>) =
            missing.iter().partition(is_of_google);
        for (mut wanted, order) in [(of_google, [GOOGLE, CENTRAL]), (others, [CENTRAL, GOOGLE])] {
            for repository in order
                .into_iter()
                .chain(self.others.iter().map(String::as_str))
            {
                self.ask(repository, &wanted)?;
                wanted.retain(is_missing);
            }
        }
        Ok(())
    }

    fn bring_newest(&self, places: BTreeSet<String>) -> Result<()> {
        for place in &places {
            let _ = fs::remove_file(self.file(place));
        }
        self.bring(&places.into_iter().collect::<Vec<_>>())
    }

    fn ask(&self, repository: &str, places: &[&String]) -> Result<()> {
        let mut wanted = places.to_vec();
        for time in 1..=MOST_TIMES {
            let codes = self.ask_once(repository, &wanted)?;
            let code_of = |place: &String| codes.get(place).map_or(NO_ANSWER, String::as_str);
            wanted.retain(|it| !self.file(it).exists() && !NOT_THERE.contains(&code_of(it)));
            let Some(place) = wanted.first() else {
                break;
            };
            if time == MOST_TIMES {
                let trouble = trouble(code_of(place));
                bail!("cannot get {repository}/{place}: {trouble}");
            }
            thread::sleep(BETWEEN_TIMES * time);
        }
        Ok(())
    }

    fn part_of(&self, place: &str) -> PathBuf {
        self.file(&format!("{place}.part"))
    }

    fn ask_once(&self, repository: &str, places: &[&String]) -> Result<BTreeMap<String, String>> {
        let mut codes = BTreeMap::new();
        if places.is_empty() {
            return Ok(codes);
        }
        let mut list = String::new();
        for place in places {
            let part = self.part_of(place).display().to_string();
            writeln!(list, "url = \"{repository}/{place}\"")?;
            writeln!(list, "output = \"{}\"", part.replace('\\', "\\\\"))?;
        }
        fs::create_dir_all(&self.folder)?;
        let asked = self
            .folder
            .join(format!("asked-{}.txt", std::process::id()));
        fs::write(&asked, list)?;
        let mut ask = Command::new("curl");
        ask.args(HOW_TO_ASK.split(' '));
        ask.args(["--write-out", WHAT_TO_TELL]);
        ask.arg("--config").arg(&asked);
        let came = || {
            let parts = places.iter().map(|place| self.part_of(place).metadata());
            parts.flatten().map(|part| part.len()).sum()
        };
        let told = run_while_it_gets_on(&mut ask, PATIENCE, came);
        fs::remove_file(&asked)?;
        let told = told.context("cannot run `curl`, which brings the SDKs")?;
        for line in told.lines() {
            let mut words = line.splitn(3, ' ');
            let mut next = || words.next().unwrap_or("");
            let (exit, code, part) = (next(), next(), Path::new(next()));
            if exit == "0" && code == "200" {
                fs::rename(part, part.with_extension(""))?;
            }
            let place = places.iter().find(|place| self.part_of(place) == part);
            codes.extend(place.map(|place| (String::clone(place), code.to_owned())));
        }
        Ok(codes)
    }

    pub(super) fn needs(&mut self, releases: &[Release]) -> Result<Vec<Needs>> {
        let poms: Vec<_> = releases.iter().map(|it| described_by(it, "pom")).collect();
        self.bring(&poms)?;
        let with_module = releases.iter().filter(|release| {
            let pom = fs::read_to_string(self.file(&described_by(release, "pom")));
            pom.is_ok_and(|pom| has_module(&pom))
        });
        let modules: Vec<_> = with_module.map(|it| described_by(it, "module")).collect();
        self.bring(&modules)?;
        let needs = releases.iter().map(|it| self.needs_of(it));
        let mut needs = needs.collect::<Result<Vec<_>>>()?;
        self.settle_ranges(&mut needs)?;
        Ok(needs)
    }

    fn settle_ranges(&self, needs: &mut [Needs]) -> Result<()> {
        let dependencies = || needs.iter().flat_map(|needs| &needs.dependencies);
        let with_range = dependencies().filter(|dependency| dependency.range.is_some());
        let places: BTreeSet<_> = with_range.map(|it| versions_of(&it.artifact)).collect();
        self.bring_newest(places)?;
        for dependency in needs.iter_mut().flat_map(|needs| &mut needs.dependencies) {
            if let Some(range) = &dependency.range {
                let file = self.file(&versions_of(&dependency.artifact));
                let listed = fs::read_to_string(&file)
                    .with_context(|| format!("no repository lists {}", dependency.artifact))?;
                dependency.version = range.latest_of(versions_in(&listed)?);
            }
        }
        Ok(())
    }

    fn needs_of(&mut self, release: &Release) -> Result<Needs> {
        let module = self.file(&described_by(release, "module"));
        let mut needs = None;
        if module.exists() {
            let json = fs::read_to_string(&module)?;
            needs = gradle::read(&json).with_context(|| module.display().to_string())?;
        }
        let mut needs = match needs {
            Some(needs) => needs,
            None => self.pom(release)?.needs(release),
        };
        needs.constraints.extend(emptied_by(release));
        Ok(needs)
    }

    fn pom(&mut self, release: &Release) -> Result<Pom> {
        if let Some(known) = self.poms.get(release) {
            return Ok(known.clone());
        }
        let place = described_by(release, "pom");
        self.bring(std::slice::from_ref(&place))?;
        let file = self.file(&place);
        let Ok(xml) = fs::read_to_string(&file) else {
            bail!("no repository has {release}: neither that of Google nor Maven Central");
        };
        let pom = Pom::read(&xml, release, &mut |other| self.pom(other));
        let pom = pom.with_context(|| file.display().to_string())?;
        self.poms.insert(release.clone(), pom.clone());
        Ok(pom)
    }
}

// Kotlin took two libraries into a third one, and both are empty since. Until 1.9.20 only its plugin of Gradle
// knew that an older one of them would bring the same code twice.
fn emptied_by(release: &Release) -> Vec<Release> {
    let Release { artifact, version } = release;
    let since = Version::read(KOTLIN_HAS_BOTH).filter(|since| version >= since);
    let has_both = artifact.group == KOTLIN && artifact.name == "kotlin-stdlib";
    let Some(since) = since.filter(|_| has_both) else {
        return Vec::new();
    };
    let emptied = ["kotlin-stdlib-jdk7", "kotlin-stdlib-jdk8"].map(|name| Release {
        artifact: Artifact::new(KOTLIN, name),
        version: since.clone(),
    });
    emptied.into()
}

fn trouble(code: &str) -> String {
    match code {
        "000" => {
            "there is no answer. Without a network, an app has the SDKs that were there before"
                .into()
        }
        "200" => "only a part of it came. Try again".into(),
        code => format!("the answer is {code}"),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write as _};
    use std::net::TcpListener;
    use std::thread;

    use super::*;
    use crate::android::sdks::metadata::Dependency;

    fn release(text: &str) -> Release {
        let Dependency {
            artifact, version, ..
        } = Dependency::parse(text).expect("an artifact");
        let version = version.expect("a version");
        Release { artifact, version }
    }

    #[test]
    fn what_was_brought_once_needs_no_network() {
        let folder = std::env::temp_dir().join(format!("aratu-maven-{}", std::process::id()));
        let push = release("com.example:push:1.0");
        let place = folder.join(described_by(&push, "pom"));
        assert!(place.ends_with("com/example/push/1.0/push-1.0.pom"));
        fs::create_dir_all(place.parent().expect("a folder")).expect("a folder");
        let pom = "<project><packaging>aar</packaging><dependencies><dependency>\
            <groupId>com.example</groupId><artifactId>net</artifactId><version>2.0</version>\
            </dependency></dependencies></project>";
        fs::write(&place, pom).expect("a file");
        let mut repository = Repository::new(folder.clone(), Vec::new());
        let needs = repository.needs(&[push]).expect("what it needs");
        assert_eq!(
            needs[0].dependencies[0].artifact.to_string(),
            "com.example:net"
        );
        let file = needs[0].file.as_ref().expect("a file");
        assert_eq!(file, "push-1.0.aar");
        fs::remove_dir_all(folder).expect("the folder of this test");
    }

    #[test]
    fn a_file_of_which_only_a_part_came_is_not_kept() {
        let server = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = format!("http://{}", server.local_addr().expect("its address"));
        thread::spawn(move || {
            for link in server.incoming() {
                let mut link = link.expect("somebody who asks");
                let mut asked = [0; 1_024];
                let length = link.read(&mut asked).expect("a request");
                let is_whole = asked[..length].starts_with(b"GET /whole");
                let head = "HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\n";
                let body = if is_whole { "a module" } else { "a mo" };
                let _ = link.write_all(format!("{head}{body}").as_bytes());
            }
        });
        let folder = std::env::temp_dir().join(format!("aratu-parts-{}", std::process::id()));
        let repository = Repository::new(folder.clone(), Vec::new());
        let [whole, part] = ["whole.aar", "part.aar"].map(String::from);
        repository.ask(&address, &[&whole]).expect("a file");
        let kept = fs::read_to_string(repository.file(&whole)).expect("the file");
        assert_eq!(kept, "a module");
        let error = repository.ask(&address, &[&part]).expect_err("a part");
        assert!(error.to_string().contains("only a part"), "{error}");
        assert!(!repository.file(&part).exists());
        fs::remove_dir_all(folder).expect("the folder of this test");
    }

    #[test]
    fn a_server_that_is_busy_is_asked_again() {
        let server = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = format!("http://{}", server.local_addr().expect("its address"));
        thread::spawn(move || {
            for (asked_before, link) in server.incoming().enumerate() {
                let mut link = link.expect("somebody who asks");
                let _ = link.read(&mut [0; 1_024]).expect("a request");
                let answer = if asked_before == 0 {
                    "HTTP/1.1 503 Busy\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\na module"
                };
                let _ = link.write_all(answer.as_bytes());
            }
        });
        let folder = std::env::temp_dir().join(format!("aratu-busy-{}", std::process::id()));
        let repository = Repository::new(folder.clone(), Vec::new());
        let file = String::from("busy.aar");
        repository.ask(&address, &[&file]).expect("a file");
        let kept = fs::read_to_string(repository.file(&file)).expect("the file");
        assert_eq!(kept, "a module");
        fs::remove_dir_all(folder).expect("the folder of this test");
    }

    #[test]
    fn a_library_of_kotlin_that_another_one_has_is_the_empty_one() {
        let told = emptied_by(&release("org.jetbrains.kotlin:kotlin-stdlib:1.8.22"));
        let told: Vec<_> = told.iter().map(Release::to_string).collect();
        let empty = ["kotlin-stdlib-jdk7:1.8.0", "kotlin-stdlib-jdk8:1.8.0"];
        assert_eq!(told, empty.map(|it| format!("org.jetbrains.kotlin:{it}")));
        for other in [
            "org.jetbrains.kotlin:kotlin-stdlib:1.7.10",
            "com.example:kotlin-stdlib:1.9.0",
        ] {
            assert!(emptied_by(&release(other)).is_empty(), "{other}");
        }
    }
}
