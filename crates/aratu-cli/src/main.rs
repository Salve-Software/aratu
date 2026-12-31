//! The command line tool: creates, runs and builds apps.

mod android;
mod apple;
mod background_audio;
mod build;
mod built;
mod cache;
mod cargo;
mod command;
mod desktop;
mod device;
mod docs;
mod doctor;
mod icon;
mod languages;
mod launch;
mod linker;
mod new;
mod order;
mod other_commands;
mod output;
mod project;
mod push;
mod refresh;
mod report;
mod rough_location;
mod run;
mod session;
mod sessions;
mod sqlite;
mod symbols;
mod watch;
mod web_links;
mod widgets;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};

use crate::project::Project;

#[derive(Parser)]
#[command(
    name = "aratu",
    version,
    about = "Creates, runs and builds apps made with Aratu"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Creates a project")]
    New {
        #[arg(help = "The directory to create, with the name of the package")]
        path: PathBuf,
        #[arg(
            long,
            help = "The identifier of the app in the stores, like com.example.notes"
        )]
        identifier: Option<String>,
    },
    #[command(about = "Runs the app, and reloads it when a file is saved")]
    Run {
        #[arg(help = "`desktop`, `ios`, `android`, or the name of a device [default: desktop]")]
        devices: Vec<String>,
        #[arg(short, long, help = "The package of the app, in a workspace")]
        package: Option<String>,
        #[arg(
            long,
            help = "Start the app without reloading it, and show what it prints until it ends"
        )]
        once: bool,
    },
    #[command(about = "Plays again what was done in the app, and tells it with the lines of code")]
    Replay {
        #[arg(help = "A file, or the number of one that `aratu run` wrote [default: the last]")]
        session: Option<String>,
        #[arg(short, long, help = "The package of the app, in a workspace")]
        package: Option<String>,
        #[arg(
            long,
            value_name = "SECONDS",
            help = "Only show the app at this moment"
        )]
        at: Option<f64>,
        #[arg(
            long,
            help = "Write a picture of the app after each thing that happened"
        )]
        pictures: bool,
    },
    #[command(about = "Builds the app for release, and prints the path of the result")]
    Build {
        platform: Platform,
        #[arg(short, long, help = "The package of the app, in a workspace")]
        package: Option<String>,
        #[arg(long, default_value = cargo::DEFAULT_PROFILE, help = "The profile of cargo")]
        profile: String,
        #[arg(long, help = "Build what the store takes: an `.aab` or an `.ipa`")]
        store: bool,
        #[arg(
            long,
            conflicts_with = "store",
            help = "Build what another app shows this one with: an `.aar` or an `.xcframework`"
        )]
        library: bool,
    },
    #[command(
        about = "Sends the app on a simulator or an emulator a notification, as its server does"
    )]
    Push {
        #[arg(help = "What it says first [default: nothing, and only the app hears of it]")]
        title: Option<String>,
        #[arg(long, help = "What it says under that")]
        body: Option<String>,
        #[arg(long, help = "The link that a tap on it opens the app with")]
        link: Option<String>,
        #[arg(
            long,
            value_name = "COUNT",
            help = "The number on the icon of the app, which Android has only with a title"
        )]
        badge: Option<u32>,
        #[arg(long, value_name = "NAME=VALUE", value_parser = pair, help = "What else is beside it")]
        data: Vec<(String, String)>,
        #[arg(
            short,
            long,
            help = "`ios`, `android`, or the name of a device [default: the one that runs]"
        )]
        device: Option<String>,
        #[arg(short, long, help = "The package of the app, in a workspace")]
        package: Option<String>,
    },
    #[command(
        about = "Wakes the app on a simulator or an emulator for its work without a screen, as the system does"
    )]
    Refresh {
        #[arg(
            short,
            long,
            help = "`ios`, `android`, or the name of a device [default: the one that runs]"
        )]
        device: Option<String>,
        #[arg(short, long, help = "The package of the app, in a workspace")]
        package: Option<String>,
    },
    #[command(about = "Writes what a site needs to open the app and to share its passwords")]
    Links {
        #[arg(short, long, help = "The package of the app, in a workspace")]
        package: Option<String>,
        #[arg(long, help = "Look whether the site has it")]
        check: bool,
    },
    #[command(about = "Puts the names of functions in the report of a crash")]
    Symbolicate {
        #[arg(help = "A tombstone or a part of logcat, or an `.ips` file of Apple")]
        report: PathBuf,
        #[arg(
            long,
            help = "The symbols of the build [default: those that `build` left in `target`]"
        )]
        symbols: Vec<PathBuf>,
    },
    #[command(about = "Prints the documentation: the guide, an example and the public API")]
    Docs {
        #[arg(help = "A topic, or a word to look for [default: the list of the topics]")]
        words: Vec<String>,
    },
    #[command(about = "Lists the devices, simulators and emulators")]
    Devices,
    #[command(about = "Checks the tools that each platform needs")]
    Doctor,
    #[command(external_subcommand)]
    Other(Vec<String>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Platform {
    Desktop,
    Ios,
    Android,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destination {
    Devices,
    Store,
    AnotherApp,
}

fn main() -> ExitCode {
    report::tell_of_own_panics();
    let done = match linker::asked_for() {
        Some(linker) => linker::link(&linker),
        None => execute(Cli::parse().command).map(|()| ExitCode::SUCCESS),
    };
    match done {
        Ok(code) => code,
        Err(error) => {
            output::error(format!("{error:#}"));
            ExitCode::FAILURE
        }
    }
}

fn pair(text: &str) -> Result<(String, String), String> {
    let pair = text.split_once('=');
    let (name, value) = pair.ok_or("it is a name and a value, as in `berth=7`")?;
    Ok((name.into(), value.into()))
}

fn execute(command: Command) -> Result<()> {
    match command {
        Command::New { path, identifier } => new::create(&path, identifier),
        Command::Run {
            devices,
            package,
            once,
        } => run::run(Project::load(package.as_deref())?, &devices, once),
        Command::Replay {
            session,
            package,
            at,
            pictures,
        } => {
            let project = Project::load(package.as_deref())?;
            sessions::replay(&project, session.as_deref(), at, pictures)
        }
        Command::Build {
            platform,
            package,
            profile,
            store,
            library,
        } => {
            let project = Project::load(package.as_deref())?;
            let to = match (store, library) {
                (true, _) => Destination::Store,
                (_, true) => Destination::AnotherApp,
                _ => Destination::Devices,
            };
            let path = build::build(&project, platform, to, &profile)?;
            println!("{}", path.display());
            Ok(())
        }
        Command::Push {
            title,
            body,
            link,
            badge,
            data,
            device,
            package,
        } => {
            let project = Project::load(package.as_deref())?;
            let message = push::Message {
                title,
                body,
                link,
                badge,
                data,
            };
            push::send(&project, device.as_deref(), &message)
        }
        Command::Refresh { device, package } => {
            refresh::wake(&Project::load(package.as_deref())?, device.as_deref())
        }
        Command::Links { package, check } => {
            let project = Project::load(package.as_deref())?;
            if check {
                web_links::check(&project)
            } else {
                web_links::write(&project)
            }
        }
        Command::Symbolicate { report, symbols } => symbols::symbolicate(&report, &symbols),
        Command::Docs { words } => docs::print(&words),
        Command::Devices => {
            for device in device::all() {
                println!("{device:#}");
            }
            Ok(())
        }
        Command::Doctor => {
            doctor::check();
            Ok(())
        }
        Command::Other(words) => other_commands::tell(&words),
    }
}
