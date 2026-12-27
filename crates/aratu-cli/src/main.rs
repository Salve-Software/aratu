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
mod new;
mod order;
mod other_commands;
mod output;
mod project;
mod run;
mod session;
mod sqlite;
mod symbols;
mod watch;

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
        #[arg(long, help = "Start the app and exit, without reloading")]
        once: bool,
    },
    #[command(about = "Builds the app for release, and prints the path of the result")]
    Build {
        platform: Platform,
        #[arg(short, long, help = "The package of the app, in a workspace")]
        package: Option<String>,
        #[arg(long, default_value = "release", help = "The profile of cargo")]
        profile: String,
        #[arg(long, help = "Build what the store takes: an `.aab` or an `.ipa`")]
        store: bool,
        #[arg(
            long,
            conflicts_with = "store",
            help = "Build an `.xcframework`, for an app in Swift or Objective-C to show this one"
        )]
        framework: bool,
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
}

fn main() -> ExitCode {
    let done = match order::linker() {
        Some(linker) => order::link(&linker),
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

fn execute(command: Command) -> Result<()> {
    match command {
        Command::New { path, identifier } => new::create(&path, identifier),
        Command::Run {
            devices,
            package,
            once,
        } => run::run(Project::load(package.as_deref())?, &devices, once),
        Command::Build {
            platform,
            package,
            profile,
            store,
            framework,
        } => {
            let project = Project::load(package.as_deref())?;
            let to = if store {
                Destination::Store
            } else {
                Destination::Devices
            };
            let path = if framework {
                build::build_framework(&project, platform, &profile)?
            } else {
                build::build(&project, platform, to, &profile)?
            };
            println!("{}", path.display());
            Ok(())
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
