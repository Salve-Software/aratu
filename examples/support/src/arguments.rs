use std::process::exit;
use std::str::FromStr;

use aratu::Backend;

use crate::Options;

const SHARED_OPTIONS: &str = "\
  --auto           run a scripted sequence, without input
  --frames N       stop after N frames and print a report
  --json           print the report as one line of JSON
  --backend NAME   adaptive (the default on Apple systems and Android), layers, metal, surface,
                   vulkan or wgpu";

/// The arguments of a command line. An invalid one ends the process with a message.
#[derive(Debug)]
pub struct Arguments(Vec<String>);

impl Arguments {
    pub fn from_env() -> Self {
        Self(std::env::args().skip(1).collect())
    }

    /// Splits the arguments that an Android app was built with.
    pub fn from_script(script: Option<&str>) -> Self {
        let words = script.unwrap_or_default().split_whitespace();
        Self(words.map(str::to_owned).collect())
    }

    /// Takes a flag, and returns whether it was there.
    pub fn flag(&mut self, name: &str) -> bool {
        let index = self.0.iter().position(|argument| argument == name);
        if let Some(index) = index {
            self.0.remove(index);
        }
        index.is_some()
    }

    /// Takes an option and its value.
    pub fn option<T: FromStr>(&mut self, name: &str) -> Option<T> {
        let index = self.0.iter().position(|argument| argument == name)?;
        self.0.remove(index);
        if index == self.0.len() {
            fail(&format!("{name} needs a value"));
        }
        let value = self.0.remove(index);
        match value.parse() {
            Ok(value) => Some(value),
            Err(_) => fail(&format!("{name} does not accept {value:?}")),
        }
    }

    /// Takes the options that every example accepts, and ends the process if anything is left.
    /// `usage` describes the options of this example.
    pub fn finish(mut self, usage: &str) -> Options {
        let options = Options {
            auto: self.flag("--auto"),
            frames: self.option("--frames"),
            json: self.flag("--json"),
            backend: self.option("--backend").map_or(Backend::Auto, backend),
        };
        let Some(argument) = self.0.first() else {
            return options;
        };
        eprintln!("options:\n{usage}\n{SHARED_OPTIONS}");
        if argument == "--help" || argument == "-h" {
            exit(0);
        }
        fail(&format!("unknown option {argument}"));
    }
}

fn backend(name: String) -> Backend {
    match name.as_str() {
        "wgpu" => Backend::Wgpu,
        "metal" => Backend::Metal,
        "surface" => Backend::Surface,
        "vulkan" => Backend::Vulkan,
        "layers" => Backend::Layers,
        "adaptive" => Backend::Adaptive,
        _ => fail(&format!("--backend does not accept {name:?}")),
    }
}

/// Prints an error and ends the process.
pub fn fail(message: &str) -> ! {
    eprintln!("error: {message}");
    exit(2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_taken_in_any_order() {
        let script = "--count 40 --auto --speed 1.5 --whole --backend metal";
        let mut arguments = Arguments::from_script(Some(script));
        assert!(arguments.flag("--whole") && !arguments.flag("--whole"));
        assert_eq!(arguments.option("--speed"), Some(1.5));
        assert_eq!(arguments.option("--count"), Some(40));
        assert_eq!(arguments.option::<u32>("--fling"), None);
        let options = arguments.finish("");
        assert!(options.auto && !options.json);
        assert_eq!(options.backend, Backend::Metal);
    }

    #[test]
    fn a_missing_script_has_no_arguments() {
        let options = Arguments::from_script(None).finish("");
        assert!(!options.auto && options.frames.is_none());
    }
}
