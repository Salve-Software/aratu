//! A device where the app runs, and its connection to the tool.

use std::fs;
use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::Child;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use aratu_dev::{FromApp, ToApp};

use crate::cargo::{BuildErrors, Built, Output, Progress, Toolchain};
use crate::device::Device;
use crate::project::Project;
use crate::sessions::{Keeper, Kept};

const START_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) enum AppEvent {
    Connected(TcpStream),
    Message(FromApp),
    Closed,
}

enum App {
    Starting { since: Instant, is_outdated: bool },
    Running(TcpStream),
    Closed,
}

pub(crate) struct Session {
    pub(crate) device: Device,
    toolchain: Toolchain,
    address: SocketAddr,
    app: App,
    process: Option<Child>,
    framework_version: Option<SystemTime>,
}

impl Session {
    pub(crate) fn new(
        mut device: Device,
        project: &Project,
        on_event: impl Fn(AppEvent) + Send + 'static,
    ) -> Result<Self> {
        device.start()?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let keeper = Keeper::new(project, &device);
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let _ = forward(&stream, keeper.begin(), &on_event);
            }
        });
        Ok(Self {
            toolchain: device.toolchain(project)?,
            device,
            address,
            app: App::Closed,
            process: None,
            framework_version: None,
        })
    }

    pub(crate) fn launch(&mut self, project: &Project) -> Result<()> {
        let output = self.device.output();
        let built = self
            .toolchain
            .build_for_development(project, output, Progress::Shown)?;
        self.close();
        let process = self
            .device
            .launch(project, &self.toolchain, &built, self.address)?;
        self.process = Some(process);
        self.framework_version = framework_version(&built);
        self.app = App::Starting {
            since: Instant::now(),
            is_outdated: false,
        };
        Ok(())
    }

    pub(crate) fn update(&mut self, project: &Project) -> Result<()> {
        let has_ended = self.has_ended();
        match &mut self.app {
            App::Running(_) => self.reload(project),
            App::Starting { since, is_outdated }
                if !has_ended && since.elapsed() < START_TIMEOUT =>
            {
                *is_outdated = true;
                Ok(())
            }
            App::Starting { .. } | App::Closed => self.launch(project),
        }
    }

    // The framework is loaded with the app, and cannot be replaced while it runs.
    fn reload(&mut self, project: &Project) -> Result<()> {
        let built = match self.build_library(project) {
            Ok(built) => built,
            Err(reason) => {
                self.show_errors(&reason);
                return Err(reason);
            }
        };
        if framework_version(&built) != self.framework_version {
            return self.launch(project);
        }
        let library = ToApp::Library(fs::read(&built.file)?);
        if let App::Running(stream) = &mut self.app
            && library.write_to(stream).is_ok()
        {
            return Ok(());
        }
        self.launch(project)
    }

    fn show_errors(&mut self, reason: &anyhow::Error) {
        if let Some(BuildErrors(errors)) = reason.downcast_ref()
            && let App::Running(stream) = &mut self.app
        {
            let _ = ToApp::BuildErrors(errors.join("\n")).write_to(stream);
        }
    }

    pub(crate) fn toggle_inspector(&mut self) {
        if let App::Running(stream) = &mut self.app {
            let _ = ToApp::ToggleInspector.write_to(stream);
        }
    }

    fn build_library(&self, project: &Project) -> Result<Built> {
        self.toolchain
            .build_for_development(project, Output::Library, Progress::Hidden)
    }

    pub(crate) fn build_ahead_of_reload(&self, project: &Project) -> Result<()> {
        self.build_library(project).map(drop)
    }

    pub(crate) fn connect(&mut self, stream: TcpStream, project: &Project) -> Result<()> {
        let before = std::mem::replace(&mut self.app, App::Running(stream));
        match before {
            App::Starting { is_outdated, .. } if is_outdated => self.reload(project),
            _ => Ok(()),
        }
    }

    pub(crate) fn disconnect(&mut self) {
        if matches!(self.app, App::Running(_)) {
            self.app = App::Closed;
        }
    }

    pub(crate) fn is_closed(&self) -> bool {
        matches!(self.app, App::Closed)
    }

    pub(crate) fn wait(&mut self) {
        if let Some(process) = &mut self.process {
            let _ = process.wait();
        }
    }

    fn has_ended(&mut self) -> bool {
        let process = self.process.as_mut();
        process.is_none_or(|process| process.try_wait().is_ok_and(|status| status.is_some()))
    }

    pub(crate) fn was_quit_by_the_user(&mut self) -> bool {
        let is_desktop = matches!(self.device, Device::Desktop);
        let succeeded = |process: &mut Child| process.wait().is_ok_and(|status| status.success());
        is_desktop && self.process.as_mut().is_some_and(succeeded)
    }

    fn close(&mut self) {
        self.app = App::Closed;
        if let Some(mut process) = self.process.take() {
            let _ = process.kill();
            let _ = process.wait();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}

fn framework_version(built: &Built) -> Option<SystemTime> {
    let framework = built.framework.as_ref()?;
    framework.metadata().ok()?.modified().ok()
}

fn forward(stream: &TcpStream, mut session: Kept, on_event: &impl Fn(AppEvent)) -> io::Result<()> {
    stream.set_nodelay(true)?;
    on_event(AppEvent::Connected(stream.try_clone()?));
    let mut stream = stream;
    while let Ok(message) = FromApp::read_from(&mut stream) {
        match message {
            FromApp::Session(told) => session.write(&told),
            message => on_event(AppEvent::Message(message)),
        }
    }
    on_event(AppEvent::Closed);
    Ok(())
}
