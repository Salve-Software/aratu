//! One manifest of that of an app and those of its SDKs: <https://developer.android.com/build/manage-manifests>

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail};

use crate::android::MIN_SDK;
use crate::android::xml::Element;

const NAME: &str = "android:name";
const IN_CODE: &str = "tools:";
const WITH_A_CLASS: [&str; 7] = [
    "application",
    "activity",
    "activity-alias",
    "service",
    "receiver",
    "provider",
    "instrumentation",
];
const CLASSES: [&str; 6] = [
    NAME,
    "android:appComponentFactory",
    "android:backupAgent",
    "android:manageSpaceActivity",
    "android:parentActivityName",
    "android:targetActivity",
];
// There is one of each in a manifest, or in an application.
const ALONE: [&str; 4] = ["application", "queries", "supports-screens", "uses-sdk"];

pub(super) struct OfSdk {
    pub(super) name: String,
    pub(super) manifest: Element,
}

// What an app says counts more than what its SDKs say, and an earlier one of them more than a later one.
pub(super) fn merge(
    mut app: Element,
    sdks: Vec<OfSdk>,
    known: &BTreeMap<String, String>,
    without: &BTreeSet<String>,
) -> Result<Element> {
    for OfSdk { name, mut manifest } in sdks {
        prepare(&mut manifest, known).with_context(|| format!("in the manifest of {name}"))?;
        leave_out(&mut manifest, without);
        merge_children(&mut app, manifest.children);
    }
    forget_what_was_for_us(&mut app);
    Ok(app)
}

fn prepare(manifest: &mut Element, known: &BTreeMap<String, String>) -> Result<()> {
    let needed = manifest
        .child("uses-sdk")
        .and_then(|sdk| sdk.attribute("android:minSdkVersion"));
    let needed = needed.and_then(|version| version.parse::<u32>().ok());
    if let Some(needed) = needed.filter(|needed| *needed > MIN_SDK) {
        bail!("it needs a phone with API {needed}, and Aratu also runs on API {MIN_SDK}");
    }
    let package = manifest.attribute("package").unwrap_or_default().to_owned();
    fill(manifest, &package, known)
}

fn fill(element: &mut Element, package: &str, known: &BTreeMap<String, String>) -> Result<()> {
    let has_class = WITH_A_CLASS.contains(&element.name.as_str());
    for (name, value) in &mut element.attributes {
        while let Some((before, rest)) = value.split_once("${") {
            let (word, after) = rest.split_once('}').unwrap_or((rest, ""));
            let said = known.get(word).with_context(|| {
                format!(
                    "it asks for `{word}`: write it under \
                     `[package.metadata.aratu.android.placeholders]`"
                )
            })?;
            *value = format!("{before}{said}{after}");
        }
        if has_class && CLASSES.contains(&name.as_str()) {
            if value.starts_with('.') {
                *value = format!("{package}{value}");
            } else if !value.contains('.') {
                *value = format!("{package}.{value}");
            }
        }
    }
    let mut children = element.children.iter_mut();
    children.try_for_each(|child| fill(child, package, known))
}

fn leave_out(element: &mut Element, names: &BTreeSet<String>) {
    let is_wanted = |child: &Element| {
        child
            .attribute(NAME)
            .is_none_or(|name| !names.contains(name))
    };
    element.children.retain(is_wanted);
    let children = element.children.iter_mut();
    children.for_each(|child| leave_out(child, names));
}

fn merge_children(into: &mut Element, others: Vec<Element>) {
    for other in others {
        let is_unwanted = |own: &Element| {
            own.name == other.name && own.attribute("tools:node") == Some("removeAll")
        };
        if other.name == "uses-sdk" || into.children.iter().any(is_unwanted) {
            continue;
        }
        let mut own = into.children.iter_mut();
        match own.find(|own| is_the_same(own, &other)) {
            Some(own) => merge_element(own, other),
            None => into.children.push(other),
        }
    }
}

fn is_the_same(one: &Element, other: &Element) -> bool {
    if one.name != other.name {
        return false;
    }
    let key = |element: &Element| {
        let feature = element.attribute("android:glEsVersion");
        element.attribute(NAME).or(feature).map(str::to_owned)
    };
    match (key(one), key(other)) {
        (Some(one), Some(other)) => one == other,
        _ => ALONE.contains(&one.name.as_str()) || one == other,
    }
}

fn merge_element(own: &mut Element, other: Element) {
    let does = own.attribute("tools:node").unwrap_or("merge").to_owned();
    if matches!(does.as_str(), "remove" | "replace") {
        return;
    }
    let removed = own.attribute("tools:remove").unwrap_or_default().to_owned();
    for (name, value) in other.attributes {
        let is_removed = removed.split(',').any(|removed| removed.trim() == name);
        match own.attributes.iter_mut().find(|(own, _)| *own == name) {
            Some((_, own)) if is_needed_by_one(&name, &value) => *own = value,
            Some(_) => {}
            None if is_removed => {}
            None => own.attributes.push((name, value)),
        }
    }
    if does != "merge-only-attributes" {
        merge_children(own, other.children);
    }
}

fn is_needed_by_one(name: &str, value: &str) -> bool {
    name == "android:required" && value == "true"
}

fn forget_what_was_for_us(element: &mut Element) {
    element.children.retain(|child| {
        let does = child.attribute("tools:node");
        !matches!(does, Some("remove" | "removeAll"))
    });
    element
        .attributes
        .retain(|(name, _)| !name.starts_with(IN_CODE) && name != "xmlns:tools");
    element.children.iter_mut().for_each(forget_what_was_for_us);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn merged(app: &str, sdks: &[&str]) -> Result<Element> {
        let read = |inside: &str| {
            let xml = format!("<manifest package=\"com.sdk\">{inside}</manifest>");
            Element::read(&xml).expect("a manifest")
        };
        let sdks = sdks.iter().enumerate().map(|(number, inside)| OfSdk {
            name: format!("sdk {number}"),
            manifest: read(inside),
        });
        let known = [
            ("applicationId", "com.example.app"),
            ("site", "example.com"),
        ];
        let known = known.map(|(word, said)| (word.into(), said.into())).into();
        let without = ["a.SPY".into(), "com.sdk.Slow".into()].into();
        merge(read(app), sdks.collect(), &known, &without)
    }

    fn inside(element: &Element, names: &[&str]) -> Vec<String> {
        let mut at = element;
        for name in names {
            at = at.child(name).expect(name);
        }
        let told = |child: &Element| {
            let name = child.attribute(NAME).unwrap_or_default();
            format!("{} {name}", child.name).trim().to_owned()
        };
        at.children.iter().map(told).collect()
    }

    #[test]
    fn what_an_sdk_has_goes_into_the_app() {
        let app = "<uses-sdk android:minSdkVersion='30'/><uses-permission android:name='a.NET'/>\
            <application android:label='Boats'><activity android:name='a.Main'/></application>";
        let push = "<uses-sdk android:minSdkVersion='21'/><uses-permission android:name='a.NET'/>\
            <uses-permission android:name='${applicationId}.PUSH'/>\
            <application android:label='Push' android:allowBackup='true'><service android:name='.Push'/></application>";
        let merged = merged(app, &[push]).expect("one manifest");
        assert_eq!(
            inside(&merged, &[]),
            [
                "uses-sdk",
                "uses-permission a.NET",
                "application",
                "uses-permission com.example.app.PUSH"
            ]
        );
        assert_eq!(
            inside(&merged, &["application"]),
            ["activity a.Main", "service com.sdk.Push"]
        );
        let application = merged.child("application").expect("an element");
        assert_eq!(
            application.attribute("android:label"),
            Some("Boats"),
            "the app counts more"
        );
        assert_eq!(application.attribute("android:allowBackup"), Some("true"));
    }

    #[test]
    fn two_sdks_say_more_of_the_same_service() {
        let part = |name: &str| {
            format!(
                "<application><service android:name='c.Discovery' android:exported='false'>\
                 <meta-data android:name='{name}' android:value='x'/></service></application>"
            )
        };
        let sdks = [part("one"), part("two"), part("one")];
        let sdks: Vec<&str> = sdks.iter().map(String::as_str).collect();
        let merged = merged("<application/>", &sdks).expect("one manifest");
        assert_eq!(inside(&merged, &["application"]), ["service c.Discovery"]);
        let parts = inside(&merged, &["application", "service"]);
        assert_eq!(parts, ["meta-data one", "meta-data two"]);
    }

    #[test]
    fn an_app_leaves_out_what_it_does_not_want() {
        let app = "<uses-permission android:name='a.AD_ID' tools:node='remove'/>\
            <application><provider android:name='c.Init' tools:node='remove'/>\
            <service android:name='c.Push' android:exported='false' tools:remove='android:permission'/></application>";
        let sdk = "<uses-permission android:name='a.AD_ID'/><uses-permission android:name='a.NET'/>\
            <application><provider android:name='c.Init' android:authorities='x'/>\
            <service android:name='c.Push' android:permission='a.SEND' android:enabled='true'/></application>";
        let merged = merged(app, &[sdk, sdk]).expect("one manifest");
        assert_eq!(
            inside(&merged, &[]),
            ["application", "uses-permission a.NET"]
        );
        let service = merged
            .child("application")
            .and_then(|it| it.child("service"));
        let service = service.expect("the other one");
        assert_eq!(service.attribute("android:permission"), None);
        assert_eq!(service.attribute("android:enabled"), Some("true"));
        assert!(!merged.to_string().contains("tools:"), "{merged}");
    }

    #[test]
    fn what_an_app_names_is_left_out_wherever_an_sdk_has_it() {
        let sdk = "<uses-permission android:name='a.SPY'/><uses-permission android:name='a.NET'/>\
            <application><service android:name='.Slow'/><provider android:name='c.Init'>\
            <meta-data android:name='com.sdk.Slow'/><meta-data android:name='com.sdk.Log'/></provider></application>";
        let merged = merged("<application/>", &[sdk]).expect("one manifest");
        assert_eq!(
            inside(&merged, &[]),
            ["application", "uses-permission a.NET"]
        );
        assert_eq!(inside(&merged, &["application"]), ["provider c.Init"]);
        assert_eq!(
            inside(&merged, &["application", "provider"]),
            ["meta-data com.sdk.Log"]
        );
    }

    #[test]
    fn filters_and_queries_add_up_and_are_there_once() {
        let filter = |action: &str| {
            format!("<intent-filter><action android:name='{action}'/></intent-filter>")
        };
        let service = |filters: &str| {
            format!("<application><service android:name='a.S'>{filters}</service></application>")
        };
        let queries = "<queries><package android:name='com.maps'/><intent><action android:name='a.VIEW'/></intent></queries>";
        let sdk = service(&(filter("two") + &filter("one"))) + queries;
        let merged = merged(&service(&filter("one")), &[&sdk, &sdk]).expect("one manifest");
        assert_eq!(inside(&merged, &["application", "service"]).len(), 2);
        assert_eq!(
            inside(&merged, &["queries"]),
            ["package com.maps", "intent"]
        );
    }

    #[test]
    fn a_word_that_nobody_said_and_a_phone_that_is_too_old_are_told() {
        let link =
            "<application><activity android:name='a.Link' android:host='${site}'/></application>";
        let filled = merged("<application/>", &[link]).expect("one manifest");
        assert!(filled.to_string().contains("android:host=\"example.com\""));
        let unknown = merged("<application/>", &[&link.replace("site", "domain")]);
        let told = format!("{:#}", unknown.expect_err("no such word"));
        assert!(
            told.contains("sdk 0") && told.contains("`domain`"),
            "{told}"
        );
        let new = merged(
            "<application/>",
            &["<uses-sdk android:minSdkVersion='35'/>"],
        );
        assert!(format!("{:#}", new.expect_err("too new")).contains("API 35"));
    }

    #[test]
    fn what_one_of_them_needs_is_needed() {
        let feature = |is_needed: &str| {
            format!("<uses-feature android:name='camera' android:required='{is_needed}'/>")
        };
        for (app, sdk, is_needed) in [
            ("false", "true", "true"),
            ("true", "false", "true"),
            ("false", "false", "false"),
        ] {
            let merged = merged(&feature(app), &[&feature(sdk)]).expect("one manifest");
            let is = merged
                .child("uses-feature")
                .and_then(|it| it.attribute("android:required"));
            assert_eq!(is, Some(is_needed));
        }
    }
}
