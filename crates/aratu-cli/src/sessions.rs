//! What was done in the apps that `aratu run` opened: a file for each session, in `target`, which
//! `aratu replay` plays with the app as it is now.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::cargo::{Output, Progress};
use crate::device::Device;
use crate::project::Project;
use crate::{desktop, output};

const EXTENSION: &str = "aratu";
const MOST_KEPT: usize = 20;
const MOST_BYTES: u64 = 512 << 20;
const BEGINS_ANOTHER: u8 = b'{';
const LETTERS: &str = "letters";
const FONTS_OF_ANDROID: &str = "/system/fonts/";

#[derive(Clone)]
pub(crate) struct Keeper {
    folder: PathBuf,
    device: Device,
}

pub(crate) struct Kept {
    keeper: Keeper,
    fonts: HashMap<String, Option<String>>,
    file: Option<File>,
}

fn folder_of(project: &Project) -> PathBuf {
    project.development_directory().join("sessions")
}

fn number_of(file: &Path) -> Option<u32> {
    let name = file.file_stem()?.to_str()?;
    name.split('-').next()?.parse().ok()
}

fn from_first_to_last(folder: &Path) -> Vec<(u32, PathBuf)> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let files = entries.map(|entry| entry.path());
    let files = files.filter(|file| file.extension() == Some(OsStr::new(EXTENSION)));
    let numbered = files.filter_map(|file| Some((number_of(&file)?, file)));
    let mut sessions: Vec<_> = numbered.collect();
    sessions.sort();
    sessions
}

fn too_old(sessions: &[(u32, PathBuf)], most_bytes: u64) -> impl Iterator<Item = &Path> {
    let mut bytes = 0;
    let from_the_last = sessions.iter().rev().enumerate();
    from_the_last.filter_map(move |(at, (_, file))| {
        bytes += fs::metadata(file).map_or(0, |about| about.len());
        (at + 1 >= MOST_KEPT || bytes > most_bytes).then_some(file.as_path())
    })
}

fn in_a_file_name(device: &str) -> String {
    let name = device.to_lowercase();
    let words = name.split(|letter: char| !letter.is_alphanumeric());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join("-")
}

impl Keeper {
    pub(crate) fn new(project: &Project, device: &Device) -> Self {
        Self {
            folder: folder_of(project),
            device: device.clone(),
        }
    }

    pub(crate) fn begin(&self) -> Kept {
        Kept {
            keeper: self.clone(),
            fonts: HashMap::new(),
            file: None,
        }
    }

    fn name(&self) -> String {
        in_a_file_name(&self.device.to_string())
    }

    fn create(&self) -> io::Result<File> {
        fs::create_dir_all(&self.folder)?;
        let before = from_first_to_last(&self.folder);
        let next = before.last().map_or(1, |(number, _)| number + 1);
        for old in too_old(&before, MOST_BYTES) {
            fs::remove_file(old)?;
        }
        let name = format!("{next}-{}.{EXTENSION}", self.name());
        File::create_new(self.folder.join(name))
    }

    fn bring_font(&self, file: &str) -> Option<String> {
        let file = Path::new(file);
        let folder = format!("{LETTERS}/{}", self.name());
        let brought = format!("{folder}/{}", file.file_name()?.to_str()?);
        fs::create_dir_all(self.folder.join(folder)).ok()?;
        self.device
            .copy_file(file, &self.folder.join(&brought))
            .ok()?;
        Some(brought)
    }
}

// An app tells the files of the fonts that it uses. Those of a simulator are on this computer already.
fn fonts_of_android(told: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(told);
    let places = text.match_indices(FONTS_OF_ANDROID);
    let files = places.filter_map(|(at, _)| text[at..].split('"').next());
    files.map(str::to_owned).collect()
}

impl Kept {
    pub(crate) fn write(&mut self, told: &[u8]) {
        if let Err(error) = self.try_write(told) {
            output::warn("Session", format!("it cannot be written: {error}"));
            self.file = None;
        }
    }

    fn try_write(&mut self, told: &[u8]) -> io::Result<()> {
        for font in fonts_of_android(told) {
            let bring = || self.keeper.bring_font(&font);
            self.fonts.entry(font.clone()).or_insert_with(bring);
        }
        if told.first() != Some(&BEGINS_ANOTHER) {
            let file = self.file.as_mut();
            return file.map_or(Ok(()), |file| file.write_all(told));
        }
        let mut file = self.keeper.create()?;
        match self.with_letters_beside(told) {
            Some(line) => writeln!(file, "{line}")?,
            None => file.write_all(told)?,
        }
        self.file = Some(file);
        Ok(())
    }

    fn with_letters_beside(&self, first_line: &[u8]) -> Option<Value> {
        let mut line: Value = serde_json::from_slice(first_line).ok()?;
        for file in line.get_mut(LETTERS)?.as_array_mut()? {
            let brought = file.as_str().and_then(|file| self.fonts.get(file)?.clone());
            if let Some(brought) = brought {
                *file = brought.into();
            }
        }
        Some(line)
    }
}

fn find(project: &Project, session: Option<&str>) -> Result<PathBuf> {
    let folder = folder_of(project);
    let all = from_first_to_last(&folder);
    let folder = folder.display();
    let Some(asked) = session else {
        let last = all.into_iter().next_back();
        return last.map(|(_, file)| file).with_context(|| {
            format!(
                "there is no session in {folder}: `aratu run` writes one each time that the app opens"
            )
        });
    };
    if Path::new(asked).is_file() {
        return Ok(asked.into());
    }
    let number = asked.parse().ok();
    let known = all.into_iter().find(|(known, _)| Some(*known) == number);
    known
        .map(|(_, file)| file)
        .with_context(|| format!("{asked} is no file, and no number of one in {folder}"))
}

pub(crate) fn replay(
    project: &Project,
    session: Option<&str>,
    at: Option<f64>,
    has_pictures: bool,
) -> Result<()> {
    let session = find(project, session)?.canonicalize()?;
    let toolchain = Device::Desktop.toolchain(project)?;
    let built = toolchain.build_for_development(project, Output::Executable, Progress::Shown)?;
    output::status("Playing", session.display());
    let pictures = session.with_extension("");
    let mut environment = vec![(aratu_dev::REPLAY_VARIABLE, session.into_os_string())];
    environment.extend(at.map(|at| (aratu_dev::MOMENT_VARIABLE, at.to_string().into())));
    let has_pictures = has_pictures || at.is_some();
    if has_pictures {
        fs::create_dir_all(&pictures)?;
        environment.push((aratu_dev::PICTURES_VARIABLE, pictures.clone().into()));
    }
    let status = desktop::launch(&toolchain, &built, &environment)?.wait()?;
    if has_pictures {
        output::status("Pictures", pictures.display());
    }
    if !status.success() {
        bail!("the app ended with {status}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keeper(name: &str) -> Keeper {
        let folder = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        Keeper {
            folder,
            device: Device::Desktop,
        }
    }

    #[test]
    fn each_session_has_a_file_and_the_oldest_ones_go() {
        let keeper = keeper("sessions");
        for number in 0..MOST_KEPT + 3 {
            let mut kept = keeper.begin();
            kept.write(b"{first line}\n");
            kept.write(&[number as u8; 3]);
        }
        let all = from_first_to_last(&keeper.folder);
        let numbers: Vec<u32> = all.iter().map(|(number, _)| *number).collect();
        assert_eq!(numbers, (4..=MOST_KEPT as u32 + 3).collect::<Vec<_>>());
        let (_, last) = all.last().expect("some");
        assert_eq!(last.file_name(), Some(OsStr::new("23-desktop.aratu")));
        let written = fs::read(last).expect("a file");
        assert_eq!(written, b"{first line}\n\x16\x16\x16");
        fs::remove_dir_all(&keeper.folder).expect("the folder of this test");
    }

    #[test]
    fn large_sessions_go_sooner() {
        let keeper = keeper("large");
        for _ in 0..4 {
            let mut kept = keeper.begin();
            kept.write(b"{first line}\n");
            kept.write(&[0; 87]);
        }
        let all = from_first_to_last(&keeper.folder);
        let names = |most: u64| -> Vec<u32> { too_old(&all, most).filter_map(number_of).collect() };
        assert_eq!(names(400), [0; 0]);
        assert_eq!(names(250), [2, 1]);
        fs::remove_dir_all(&keeper.folder).expect("the folder of this test");
    }

    #[test]
    fn a_new_version_of_the_app_has_a_session_of_its_own() {
        let keeper = keeper("versions");
        let mut kept = keeper.begin();
        kept.write(&[1, 2]);
        assert!(
            from_first_to_last(&keeper.folder).is_empty(),
            "it is of none"
        );
        kept.write(b"{one}\n");
        kept.write(b"{two}\n");
        kept.write(&[3]);
        let files = from_first_to_last(&keeper.folder).into_iter();
        let written = files.map(|(_, file)| fs::read(file).expect("one"));
        let written: Vec<Vec<u8>> = written.collect();
        assert_eq!(written, [b"{one}\n".to_vec(), b"{two}\n\x03".to_vec()]);
        fs::remove_dir_all(&keeper.folder).expect("the folder of this test");
    }

    #[test]
    fn a_device_has_a_name_that_a_file_can_have() {
        assert_eq!(in_a_file_name("Pixel 9 (API 36)"), "pixel-9-api-36");
        assert_eq!(in_a_file_name("iPhone de João"), "iphone-de-joão");
    }

    #[test]
    fn the_fonts_that_an_app_uses_are_in_what_it_tells() {
        let told = br#"[["/system/fonts/A.ttf",{"Ok":0}],["/system/fonts/B.ttc",{"Ok":1}]]"#;
        let fonts = ["/system/fonts/A.ttf", "/system/fonts/B.ttc"];
        assert_eq!(fonts_of_android(told), fonts);
        assert!(fonts_of_android(b"\xff\x01").is_empty());
    }

    #[test]
    fn the_first_line_has_the_letters_that_were_brought() {
        let mut kept = keeper("letters").begin();
        let brought = Some("letters/a-phone/A.ttf".into());
        kept.fonts.insert("/system/fonts/A.ttf".into(), brought);
        let told = br#"{"letters":["/system/fonts/A.ttf","/system/fonts/B.ttf"]}"#;
        let line = kept.with_letters_beside(told).expect("a line");
        assert_eq!(line[LETTERS][0], "letters/a-phone/A.ttf");
        assert_eq!(line[LETTERS][1], "/system/fonts/B.ttf");
    }
}
