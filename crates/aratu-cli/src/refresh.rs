//! What an iPhone wants to know of an app that it wakes now and then.

use serde_json::Value;

use crate::background_audio::add_background_mode;
use crate::project::Project;

const REFRESH: &str = "aratu-refresh";
const FETCH: &str = "fetch";
const NAMES: &str = "BGTaskSchedulerPermittedIdentifiers";

// `aratu-refresh` asks for the task by the same name.
pub(crate) fn allow(project: &mut Project) {
    if !project.dependencies.contains(REFRESH) {
        return;
    }
    add_background_mode(&mut project.ios_info, FETCH);
    let name = format!("{}.refresh", project.identifiers.apple);
    let names = project.ios_info.entry(NAMES);
    let names = names.or_insert_with(|| Value::Array(Vec::new()));
    if let Some(names) = names.as_array_mut() {
        names.push(name.into());
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::project::tests::project;

    #[test]
    fn an_iphone_knows_the_task_by_the_name_of_the_app() {
        let mut project = project("boats");
        allow(&mut project);
        assert!(project.ios_info.is_empty());
        project.dependencies.insert(REFRESH.into());
        project
            .ios_info
            .insert(NAMES.into(), json!(["com.example.own"]));
        allow(&mut project);
        let name = format!("{}.refresh", project.identifiers.apple);
        assert_eq!(project.ios_info[NAMES], json!(["com.example.own", name]));
        assert_eq!(project.ios_info["UIBackgroundModes"], json!([FETCH]));
    }
}
