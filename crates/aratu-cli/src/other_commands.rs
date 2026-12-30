//! Commands of other tools, and what does the same here.

use anyhow::{Result, bail};

const SAME: [(&[&str], &str); 6] = [
    (
        &["create", "init", "generate"],
        "`aratu new my-app` makes a project",
    ),
    (
        &["start", "dev", "serve", "watch"],
        "`aratu run` opens the app and reloads it at each save, and `aratu run ios android` does it \
         on both phones",
    ),
    (
        &["test", "check", "clippy", "lint", "fmt", "format", "clean"],
        "a project is one of cargo, which has that: `cargo test`, `cargo check`, `cargo fmt`",
    ),
    (
        &["add", "install", "plugin"],
        "what the framework has more is a feature of it in `Cargo.toml`: `components`, `system`, \
         `notifications`, `push`, `refresh`, `widgets`, `camera`, `codes`, `location`, `maps`, \
         `charts`, `lottie`, `writing`, `biometrics`, `media`, `microphone`, `pdf`, `transfers`, \
         `auth` and `web`. A database is a crate like any other: `aratu docs database`",
    ),
    (
        &[
            "release", "publish", "package", "bundle", "archive", "deploy",
        ],
        "`aratu build ios --store` and `aratu build android --store` make what the stores take",
    ),
    (
        &["emulators", "simulators", "list"],
        "`aratu devices` lists them, and `aratu run` starts the one that it needs",
    ),
];

pub(crate) fn tell(words: &[String]) -> Result<()> {
    let name = words.first().map_or("", String::as_str);
    match SAME.iter().find(|(names, _)| names.contains(&name)) {
        Some((_, same)) => bail!("there is no `aratu {name}`: {same}"),
        None => bail!("there is no `aratu {name}`: `aratu help` lists the commands"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_of_another_tool_leads_to_the_one_here() {
        let told = |name: &str| {
            let error = tell(&[name.to_owned()]).expect_err("no such command");
            error.to_string()
        };
        assert!(told("create").contains("`aratu new my-app`"));
        assert!(told("test").contains("`cargo test`"));
        assert!(told("zzz").contains("`aratu help`"));
    }
}
