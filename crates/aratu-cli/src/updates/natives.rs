//! The functions of an app that Java calls by their names, as Java knows them.

use std::path::Path;

use anyhow::{Context, Result};

use crate::android::sdk::java_tool;
use crate::command::run;

const START: &str = "Java_";

#[derive(Debug, PartialEq, Eq)]
struct Native {
    class: String,
    method: String,
    arguments: Option<String>,
}

pub(super) fn is_one(symbol: &str) -> bool {
    symbol.starts_with(START)
}

pub(super) fn told_to_java(symbol: &str, classes: &Path) -> Result<String> {
    let native = Native::from_symbol(symbol).with_context(|| format!("{symbol} is no name"))?;
    let mut ask = java_tool("javap");
    ask.args(["-s", "-p", "-cp"]).arg(classes);
    let told = run(ask.arg(&native.class))?;
    let signature = native.signature_in(&told);
    let signature = signature.with_context(|| format!("{} has no {symbol}", native.class))?;
    Ok(format!("{} {} {signature}", native.class, native.method))
}

impl Native {
    // A function that has a name with another one says the types of its arguments, too.
    fn from_symbol(symbol: &str) -> Option<Self> {
        let name = symbol.strip_prefix(START)?;
        let (name, arguments) = match name.split_once("__") {
            Some((name, arguments)) => (name, Some(plain(arguments)?)),
            None => (name, None),
        };
        let name = plain(name)?;
        let (class, method) = name.rsplit_once('/')?;
        Some(Self {
            class: class.into(),
            method: method.into(),
            arguments,
        })
    }

    fn signature_in(&self, told: &str) -> Option<String> {
        let mut lines = told.lines();
        while let Some(line) = lines.next() {
            let name = line.split('(').next().unwrap_or_default();
            let is_native =
                line.contains(" native ") && name.split(' ').next_back() == Some(&self.method);
            if !is_native {
                continue;
            }
            let signature = lines.next()?.trim().strip_prefix("descriptor: ")?;
            let is_this = |arguments: &String| signature.starts_with(&format!("({arguments})"));
            if self.arguments.as_ref().is_none_or(is_this) {
                return Some(signature.to_owned());
            }
        }
        None
    }
}

fn plain(name: &str) -> Option<String> {
    let mut plain = String::new();
    let mut letters = name.chars();
    while let Some(letter) = letters.next() {
        if letter != '_' {
            plain.push(letter);
            continue;
        }
        let mut after = letters.clone();
        let written = match after.next() {
            Some('1') => '_',
            Some('2') => ';',
            Some('3') => '[',
            Some('0') => {
                let digits: String = after.by_ref().take(4).collect();
                char::from_u32(u32::from_str_radix(&digits, 16).ok()?)?
            }
            _ => {
                plain.push('/');
                continue;
            }
        };
        plain.push(written);
        letters = after;
    }
    Some(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLD: &str = "Compiled from \"Native.java\"\nfinal class dev.aratu.Native {\n  long number;\n    \
        descriptor: J\n  native void run();\n    descriptor: ()V\n  private static native long open(int);\n    \
        descriptor: (I)J\n  private static native long open(android.app.Activity, byte[]);\n    \
        descriptor: (Landroid/app/Activity;[B)J\n}\n";

    fn signature(symbol: &str) -> Option<String> {
        let native = Native::from_symbol(symbol)?;
        assert_eq!(native.class, "dev/aratu/Native");
        native.signature_in(TOLD)
    }

    #[test]
    fn a_function_is_found_in_its_class() {
        let run = signature("Java_dev_aratu_Native_run");
        assert_eq!(run.as_deref(), Some("()V"));
        let open = signature("Java_dev_aratu_Native_open__Landroid_app_Activity_2_3B");
        assert_eq!(open.as_deref(), Some("(Landroid/app/Activity;[B)J"));
        assert_eq!(
            signature("Java_dev_aratu_Native_open__I").as_deref(),
            Some("(I)J")
        );
        assert_eq!(signature("Java_dev_aratu_Native_close"), None);
    }

    #[test]
    fn names_that_java_writes_another_way_are_read() {
        let native = Native::from_symbol("Java_com_my_1boats_Tide_set_1high_000e9");
        let native = native.expect("a name");
        assert_eq!(native.class, "com/my_boats/Tide");
        assert_eq!(native.method, "set_highé");
        assert_eq!(Native::from_symbol("JNI_OnLoad"), None);
    }
}
