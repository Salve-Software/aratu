//! What the SDKs of Firebase are told of their project: `google-services.json` as resources.
//! <https://developers.google.com/android/guides/google-services-plugin>

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

use super::manifest::escaped;

const OF_PROJECT: [(&str, &str); 4] = [
    ("project_id", "/project_info/project_id"),
    ("gcm_defaultSenderId", "/project_info/project_number"),
    ("google_storage_bucket", "/project_info/storage_bucket"),
    ("firebase_database_url", "/project_info/firebase_url"),
];
const OF_APP: [(&str, &str); 2] = [
    ("google_app_id", "/client_info/mobilesdk_app_id"),
    ("google_api_key", "/api_key/0/current_key"),
];
const IDENTIFIER: &str = "/client_info/android_client_info/package_name";
const SIGN_IN_OF_THE_WEB: u64 = 3;

pub(super) fn write(file: &Path, identifier: &str, directory: &Path) -> Result<()> {
    let json = fs::read_to_string(file)?;
    let values = values_in(&json, identifier).with_context(|| file.display().to_string())?;
    let value = |(name, value): &(&str, String)| {
        let value = escaped(value);
        format!("    <string name=\"{name}\" translatable=\"false\">{value}</string>\n")
    };
    let values: String = values.iter().map(value).collect();
    let directory = directory.join("values");
    fs::create_dir_all(&directory)?;
    let file = directory.join("firebase.xml");
    Ok(fs::write(
        file,
        format!("<resources>\n{values}</resources>\n"),
    )?)
}

fn values_in(json: &str, identifier: &str) -> Result<Vec<(&'static str, String)>> {
    let told: Value = serde_json::from_str(json)?;
    let apps = told["client"].as_array().map(Vec::as_slice);
    let mut apps = apps.unwrap_or_default().iter();
    let app = apps.find(|app| app.pointer(IDENTIFIER).is_some_and(|own| own == identifier));
    let app = app.with_context(|| {
        format!("it has no app `{identifier}`: add one in the console of Firebase, and load the file again")
    })?;
    let ways_in = app["oauth_client"].as_array().map(Vec::as_slice);
    let mut ways_in = ways_in.unwrap_or_default().iter();
    let of_the_web = ways_in.find(|way| way["client_type"] == SIGN_IN_OF_THE_WEB);
    let of_the_web = of_the_web.map(|way| ("default_web_client_id", &way["client_id"]));
    let of_project = OF_PROJECT
        .iter()
        .filter_map(|(name, at)| Some((*name, told.pointer(at)?)));
    let of_app = OF_APP
        .iter()
        .filter_map(|(name, at)| Some((*name, app.pointer(at)?)));
    let all = of_project.chain(of_app).chain(of_the_web);
    let texts = all.filter_map(|(name, value)| Some((name, value.as_str()?.to_owned())));
    Ok(texts.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLD: &str = r#"{
        "project_info": {
            "project_number": "1035469437089",
            "project_id": "boats",
            "storage_bucket": "boats.firebasestorage.app"
        },
        "client": [
            { "client_info": { "mobilesdk_app_id": "1:7:android:1",
                "android_client_info": { "package_name": "com.example.cars" } } },
            { "client_info": { "mobilesdk_app_id": "1:7:android:2",
                "android_client_info": { "package_name": "com.example.boats" } },
              "oauth_client": [
                { "client_id": "phone.example", "client_type": 1 },
                { "client_id": "web.example", "client_type": 3 } ],
              "api_key": [ { "current_key": "AIza" } ] }
        ]
    }"#;

    #[test]
    fn an_app_gets_the_values_of_its_own_part_of_the_project() {
        let values = values_in(TOLD, "com.example.boats").expect("the values");
        let values: Vec<(&str, &str)> = values
            .iter()
            .map(|(name, value)| (*name, &**value))
            .collect();
        assert_eq!(
            values,
            [
                ("project_id", "boats"),
                ("gcm_defaultSenderId", "1035469437089"),
                ("google_storage_bucket", "boats.firebasestorage.app"),
                ("google_app_id", "1:7:android:2"),
                ("google_api_key", "AIza"),
                ("default_web_client_id", "web.example"),
            ]
        );
    }

    #[test]
    fn a_file_for_another_app_is_told() {
        let refused = values_in(TOLD, "com.example.trains").expect_err("no such app");
        assert!(
            refused.to_string().contains("`com.example.trains`"),
            "{refused}"
        );
        assert!(values_in("{}", "com.example.boats").is_err());
    }
}
