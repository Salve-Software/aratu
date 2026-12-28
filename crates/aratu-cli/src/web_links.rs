//! Links of the web that open the app, and the files by which their site agrees to it.

mod live;

use std::collections::BTreeSet;
use std::fs;

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

use crate::output::{status, warn};
use crate::project::Project;
use crate::{android, apple};

const WEB: &str = "https://";
const FOLDER: &str = ".well-known";
const FOR_ANDROID: &str = "assetlinks.json";
const FOR_APPLE: &str = "apple-app-site-association";
const UNKNOWN_TEAM: &str = "TEAMID";

// The pages of a site whose address goes on with a path. An empty one is for all of them.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct WebLink {
    pub(crate) host: String,
    pub(crate) path: String,
}

impl WebLink {
    pub(crate) fn parse(link: &str) -> Result<Self> {
        let rest = link.trim_start_matches(WEB);
        let at = rest.find('/').unwrap_or(rest.len());
        let (host, path) = rest.split_at(at);
        let is_word = |word: &str| {
            let is_allowed = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
            !word.is_empty() && word.chars().all(is_allowed)
        };
        let mut words = host.trim_start_matches("*.").split('.');
        ensure!(
            host.contains('.') && words.all(is_word),
            "{link:?} in `links` has no site: it is written as `https://example.com`, or \
             `https://*.example.com` for all that end so"
        );
        ensure!(
            !path.contains(['*', '?', '#']),
            "{link:?} in `links` has too much: what comes after the site is how the addresses go on, \
             as in `https://example.com/boats`"
        );
        Ok(Self {
            host: host.to_ascii_lowercase(),
            path: path.trim_end_matches('/').to_owned(),
        })
    }

    fn site(&self) -> &str {
        self.host.trim_start_matches("*.")
    }
}

pub(crate) fn split(links: BTreeSet<String>) -> Result<(BTreeSet<String>, BTreeSet<WebLink>)> {
    let (web, schemes): (BTreeSet<_>, _) =
        links.into_iter().partition(|link| link.starts_with(WEB));
    for scheme in &schemes {
        let is_allowed = |letter: char| letter.is_ascii_alphanumeric() || "+-.".contains(letter);
        let is_scheme = scheme.starts_with(|first: char| first.is_ascii_alphabetic())
            && scheme.chars().all(is_allowed);
        ensure!(
            is_scheme && !["http", "https"].contains(&scheme.as_str()),
            "{scheme:?} in `links` is no scheme of an app and no address of the web: one is written as \
             `my-app`, for `my-app://boats/3`, and the other as `https://example.com`"
        );
    }
    let web = web.iter().map(|link| WebLink::parse(link));
    Ok((schemes, web.collect::<Result<_>>()?))
}

struct Files {
    for_android: Value,
    for_apple: Value,
}

fn files_of(project: &Project, site: &str, fingerprints: &[&str], teams: &[&str]) -> Files {
    let links = project.web_links.iter().filter(|link| link.site() == site);
    let pages: Vec<Value> = links
        .map(|link| json!({ "/": format!("{}*", link.path) }))
        .collect();
    let identifier = &project.identifiers.apple;
    let apps: Vec<String> = teams
        .iter()
        .map(|team| format!("{team}.{identifier}"))
        .collect();
    Files {
        for_android: json!([{
            "relation": ["delegate_permission/common.handle_all_urls"],
            "target": {
                "namespace": "android_app",
                "package_name": project.identifiers.android,
                "sha256_cert_fingerprints": fingerprints,
            },
        }]),
        for_apple: json!({
            "applinks": { "details": [{ "appIDs": apps, "components": pages }] },
        }),
    }
}

fn sites_of(project: &Project) -> Result<BTreeSet<&str>> {
    ensure!(
        !project.web_links.is_empty(),
        "no address of the web opens this app: add one, as `\"https://example.com\"`, to `links` in \
         `[package.metadata.aratu]`"
    );
    Ok(project.web_links.iter().map(WebLink::site).collect())
}

pub(crate) fn write(project: &Project) -> Result<()> {
    let sites = sites_of(project)?;
    let (fingerprint, is_of_store) = android::fingerprint()?;
    let team = apple::signing::team()?;
    for site in sites {
        let team = team.as_deref().unwrap_or(UNKNOWN_TEAM);
        let files = files_of(project, site, &[&fingerprint], &[team]);
        let folder = project
            .target_directory
            .join("links")
            .join(site)
            .join(FOLDER);
        fs::create_dir_all(&folder).with_context(|| folder.display().to_string())?;
        for (name, contents) in [
            (FOR_ANDROID, &files.for_android),
            (FOR_APPLE, &files.for_apple),
        ] {
            let text = serde_json::to_string_pretty(contents)?;
            fs::write(folder.join(name), text + "\n")?;
            println!("{}", folder.join(name).display());
        }
        status(
            "Next",
            format!(
                "put both at https://{site}/{FOLDER}/, as `application/json` and without a redirect, \
                 and then ask `aratu links --check`"
            ),
        );
    }
    if !is_of_store {
        warn(
            "Android",
            "the file has the key of this computer, for development: set ARATU_KEYSTORE for that of the \
             store, and add the one that Google Play signs with, which its console shows",
        );
    }
    if team.is_none() {
        warn(
            "iOS",
            format!(
                "{UNKNOWN_TEAM} in the file is for the team of your account, of ten letters and digits: set \
                 ARATU_PROVISIONING_PROFILE, or write it there"
            ),
        );
    }
    Ok(())
}

pub(crate) fn check(project: &Project) -> Result<()> {
    let sites = sites_of(project)?;
    let (fingerprint, is_of_store) = android::fingerprint()?;
    let fingerprints: &[&str] = if is_of_store { &[&fingerprint] } else { &[] };
    let team = apple::signing::team()?;
    let mut are_right = true;
    for site in sites {
        let files = files_of(project, site, fingerprints, team.as_deref().as_slice());
        are_right &= live::is_right(site, &files);
    }
    ensure!(are_right, "the phones open these addresses in a browser");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;

    fn split_all(links: &[&str]) -> Result<(BTreeSet<String>, BTreeSet<WebLink>)> {
        split(links.iter().map(ToString::to_string).collect())
    }

    fn web(host: &str, path: &str) -> WebLink {
        WebLink {
            host: host.into(),
            path: path.into(),
        }
    }

    #[test]
    fn a_scheme_and_a_site_are_told_apart() {
        let links = [
            "my-app",
            "https://Example.com/boats/",
            "https://*.example.com",
        ];
        let (schemes, sites) = split_all(&links).expect("three links");
        assert!(schemes.iter().eq(["my-app"]));
        let expected = [web("*.example.com", ""), web("example.com", "/boats")];
        assert!(sites.into_iter().eq(expected));
    }

    #[test]
    fn what_is_neither_is_told_how_to_be_written() {
        for (link, told) in [
            ("my-app://", "one is written as `my-app`"),
            ("http://example.com", "the other as `https://example.com`"),
            ("https", "one is written as `my-app`"),
            ("https://example", "has no site"),
            ("https://", "has no site"),
            ("https://example.com:8080", "has no site"),
            ("https://example.com/boats/*", "has too much"),
        ] {
            let refused = split_all(&[link]).expect_err(link).to_string();
            assert!(refused.contains(told), "{refused}");
        }
    }

    #[test]
    fn the_files_name_the_app_and_its_pages() {
        let mut project = project("boats");
        project.web_links = [
            web("*.example.com", ""),
            web("example.com", "/boats"),
            web("example.org", ""),
        ]
        .into();
        let files = files_of(&project, "example.com", &["AA:BB"], &["TEAM"]);
        let target = &files.for_android[0]["target"];
        assert_eq!(target["package_name"], "com.example.boats");
        assert_eq!(target["sha256_cert_fingerprints"], json!(["AA:BB"]));
        let details = &files.for_apple["applinks"]["details"][0];
        assert_eq!(details["appIDs"], json!(["TEAM.com.example.boats"]));
        let pages = json!([{ "/": "*" }, { "/": "/boats*" }]);
        assert_eq!(details["components"], pages);
    }
}
