//! What the phones want to know of an app that is only told the part of the town.

use anyhow::{Result, ensure};

use crate::project::Project;

const LOCATION: &str = "aratu-location";
const EXACT: &str = "android.permission.ACCESS_FINE_LOCATION";
const IS_ROUGH: &str = "NSLocationDefaultAccuracyReduced";

pub(crate) fn ask_for_no_more(project: &mut Project) -> Result<()> {
    ensure!(
        project.dependencies.contains(LOCATION),
        "`location = \"rough\"` in `[package.metadata.aratu]` is for an app that asks where the phone is: \
         add `\"location\"` to the `features` of `aratu` in `Cargo.toml`"
    );
    project.permissions.remove(EXACT);
    project.ios_info.insert(IS_ROUGH.into(), true.into());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;

    #[test]
    fn an_app_for_the_weather_does_not_ask_for_the_street() {
        let mut project = project("weather");
        let rough = "android.permission.ACCESS_COARSE_LOCATION";
        project.dependencies.insert(LOCATION.into());
        project.permissions.extend([EXACT, rough].map(Into::into));
        ask_for_no_more(&mut project).expect("it has the feature");
        assert!(project.permissions.iter().eq([rough]));
        assert_eq!(project.ios_info[IS_ROUGH], true);
    }

    #[test]
    fn an_app_that_asks_for_no_place_is_told_the_feature() {
        let refused = ask_for_no_more(&mut project("notes")).expect_err("it asks for none");
        let told = refused.to_string();
        assert!(
            told.contains("add `\"location\"` to the `features`"),
            "{told}"
        );
    }
}
