//! Runs the app on one or more devices, and reloads it when a file is saved.

use std::io::stdin;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use aratu_dev::FromApp;

use crate::device::{self, Device};
use crate::launch::Color;
use crate::output::{error, status, warn};
use crate::project::Project;
use crate::report::Report;
use crate::session::{AppEvent, Session};
use crate::watch::watch;

// Several files can be saved at once, and each one is an event.
const SAVE_WINDOW: Duration = Duration::from_millis(20);

enum Event {
    Saved(Vec<PathBuf>),
    Typed(String),
    App(usize, AppEvent),
}

pub(crate) fn run(project: Project, devices: &[String], once: bool) -> Result<()> {
    let (events, received) = channel();
    let desktop = [String::from("desktop")];
    let devices = if devices.is_empty() {
        &desktop
    } else {
        devices
    };
    let mut sessions = Vec::new();
    for (number, query) in devices.iter().enumerate() {
        let app_events = events.clone();
        let mut session = Session::new(device::find(query)?, &project, move |event| {
            let _ = app_events.send(Event::App(number, event));
        })?;
        session.launch(&project)?;
        sessions.push(session);
    }
    if once {
        sessions.iter_mut().for_each(Session::wait);
        return Ok(());
    }

    let typed = events.clone();
    thread::spawn(move || {
        for line in stdin().lines().map_while(Result::ok) {
            let _ = typed.send(Event::Typed(line));
        }
    });
    let _watcher = watch(&project.sources, move |files| {
        let _ = events.send(Event::Saved(files));
    })?;
    for session in &sessions {
        session.build_ahead_of_reload(&project)?;
    }
    let mut reloader = Reloader {
        project,
        sessions,
        events: received,
        saved: Vec::new(),
        saved_at: Instant::now(),
        report: None,
    };
    while reloader.step().is_continue() {}
    Ok(())
}

struct Reloader {
    project: Project,
    sessions: Vec<Session>,
    events: Receiver<Event>,
    saved: Vec<PathBuf>,
    saved_at: Instant,
    report: Option<Report>,
}

impl Reloader {
    fn step(&mut self) -> ControlFlow<()> {
        match self.events.recv() {
            Ok(event) => self.handle(event)?,
            Err(_) => return ControlFlow::Break(()),
        }
        while !self.saved.is_empty() {
            while let Ok(event) = self.events.recv_timeout(SAVE_WINDOW) {
                self.handle(event)?;
            }
            let files = std::mem::take(&mut self.saved);
            self.update_apps(&files)?;
        }
        ControlFlow::Continue(())
    }

    fn handle(&mut self, event: Event) -> ControlFlow<()> {
        match event {
            Event::App(number, event) => self.handle_app(number, event),
            Event::Typed(line) => {
                match line.trim() {
                    "i" => self.sessions.iter_mut().for_each(Session::toggle_inspector),
                    "b" => self.report.take().map_or_else(
                        || status("Nothing", "broke in Aratu that is not reported"),
                        Report::open,
                    ),
                    _ => {}
                }
                ControlFlow::Continue(())
            }
            Event::Saved(files) => {
                if self.saved.is_empty() {
                    self.saved_at = Instant::now();
                }
                self.saved.extend(files);
                ControlFlow::Continue(())
            }
        }
    }

    fn update_apps(&mut self, files: &[PathBuf]) -> ControlFlow<()> {
        let needs_restart = files.iter().any(|file| !is_reloadable(file));
        if needs_restart {
            match Project::load(Some(&self.project.package)) {
                Ok(project) => self.project = project,
                Err(reason) => error(format!("{reason:#}")),
            }
        }
        for number in 0..self.sessions.len() {
            let session = &mut self.sessions[number];
            let updated = if needs_restart {
                status("Restarting", &session.device);
                session.launch(&self.project)
            } else {
                session.update(&self.project)
            };
            if let Err(reason) = updated {
                error(format!("{reason:#}"));
            }
            while let Ok(event) = self.events.try_recv() {
                self.handle(event)?;
            }
        }
        ControlFlow::Continue(())
    }

    fn handle_app(&mut self, number: usize, event: AppEvent) -> ControlFlow<()> {
        let session = &mut self.sessions[number];
        match event {
            AppEvent::Connected(stream) => {
                let device = &session.device;
                status(
                    "Running",
                    format!("on {device}. It reloads at each save. `i` and Enter to inspect"),
                );
                if let Err(reason) = session.connect(stream, &self.project) {
                    error(format!("{reason:#}"));
                }
            }
            AppEvent::Message(FromApp::Reloaded) => {
                let seconds = self.saved_at.elapsed().as_secs_f32();
                status("Reloaded", format!("{} in {seconds:.2} s", session.device));
            }
            AppEvent::Message(FromApp::Failed(reason)) => error(reason),
            AppEvent::Message(FromApp::Selected(element)) => status("Selected", element),
            AppEvent::Message(FromApp::Session(_)) => {}
            AppEvent::Message(FromApp::Broke(crash)) => {
                let report = Report::new(crash, &session.device, &self.project);
                report.offer();
                self.report = Some(report);
            }
            AppEvent::Message(FromApp::Backgrounds(colors)) => {
                let has_its_own = self.project.ios_info.contains_key("UILaunchScreen");
                let is_checked = match session.device {
                    Device::Desktop => false,
                    Device::Simulator(_) => !has_its_own,
                    Device::Android(_) => true,
                };
                if is_checked {
                    self.project.launch.check(colors.map(Color::from));
                }
            }
            AppEvent::Closed => {
                session.disconnect();
                if session.is_closed() {
                    if session.was_quit_by_the_user() {
                        return ControlFlow::Break(());
                    }
                    let device = &session.device;
                    warn(
                        "Closed",
                        format!(
                            "{device}. It opens again at the next save, and `aratu replay` tells \
                             what was done in it"
                        ),
                    );
                }
            }
        }
        ControlFlow::Continue(())
    }
}

fn is_reloadable(file: &Path) -> bool {
    let is_manifest = file
        .file_name()
        .is_some_and(|name| name == "Cargo.toml" || name == "Cargo.lock");
    let is_java = file
        .extension()
        .is_some_and(|extension| extension == "java");
    !is_manifest && !is_java
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_outside_the_library_restarts_the_app() {
        for reloadable in ["src/lib.rs", "assets/logo.svg"] {
            assert!(is_reloadable(Path::new(reloadable)), "{reloadable}");
        }
        for other in ["Cargo.toml", "Cargo.lock", "java/dev/Camera.java"] {
            assert!(!is_reloadable(Path::new(other)), "{other}");
        }
    }
}
