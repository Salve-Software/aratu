//! The widgets of an app: what its manifest and its resources say of them, and the class of Java that each has.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::languages::{folder_of, strings};
use crate::cache::{files_in, write_folder};
use crate::project::Project;
use crate::widgets::{Size, Widget};

const RECEIVER: &str = include_str!("../../templates/widgets/receiver.xml");
const PROVIDER: &str = include_str!("../../templates/widgets/provider.xml");
const PACKAGE: &str = "dev/aratu/widgets";

pub(super) fn receivers(project: &Project) -> String {
    let widgets = project.widgets.iter();
    let receiver = |widget: &Widget| RECEIVER.replace("{name}", &widget.name);
    widgets.map(receiver).collect()
}

// Returns whether the app has any.
pub(super) fn write_resources(project: &Project, folder: &Path) -> Result<bool> {
    let languages = &project.languages;
    let mut files = BTreeMap::new();
    for widget in &project.widgets {
        let file = format!("xml/widget_{}.xml", widget.name);
        files.insert(file, provider(widget));
    }
    let mut texts = BTreeMap::new();
    for widget in &project.widgets {
        for (what, said) in [("title", &widget.title), ("about", &widget.about)] {
            let text = languages.said.get(said).map_or(said, |texts| &texts[0]);
            texts.insert(format!("widget_{}_{what}", widget.name), &**text);
        }
    }
    files.insert("values/widgets.xml".into(), strings(&texts));
    for (place, tag) in languages.tags.iter().enumerate() {
        let said = languages.texts_of(place);
        texts.extend(
            said.filter_map(|(key, text)| {
                let is_of_widget = texts.contains_key(key);
                is_of_widget.then(|| (key.to_owned(), text))
            })
            .collect::<Vec<_>>(),
        );
        files.insert(format!("{}/widgets.xml", folder_of(tag)), strings(&texts));
    }
    write_folder(folder, &files)?;
    Ok(!project.widgets.is_empty())
}

pub(super) fn write_classes(project: &Project, folder: &Path) -> Result<Vec<PathBuf>> {
    let widgets = project.widgets.iter();
    let class = |Widget { name, .. }: &Widget| {
        let package = PACKAGE.replace('/', ".");
        let class = format!("public final class Widget_{name} extends WidgetProvider {{}}");
        (
            format!("{PACKAGE}/Widget_{name}.java"),
            format!("package {package};\n\n{class}\n"),
        )
    };
    write_folder(folder, &widgets.map(class).collect())?;
    files_in(folder)
}

fn provider(widget: &Widget) -> String {
    let has = |size| widget.sizes.contains(&size);
    let is_wider_or_narrower = has(Size::Small) && widget.sizes.len() > 1;
    let is_higher_or_lower = has(Size::Large) && widget.sizes.len() > 1;
    let resized = match (is_wider_or_narrower, is_higher_or_lower) {
        (true, true) => "horizontal|vertical",
        (true, false) => "horizontal",
        (false, true) => "vertical",
        (false, false) => "none",
    };
    let [across, down] = cells(widget.sizes[0]);
    let all = widget.sizes.iter().map(|size| cells(*size));
    let least = all.reduce(|least, size| [least[0].min(size[0]), least[1].min(size[1])]);
    let [narrowest, lowest] = least.unwrap_or([across, down]).map(points);
    let numbers = [
        ("{width}", points(across)),
        ("{height}", points(down)),
        ("{across}", across),
        ("{down}", down),
        ("{narrowest}", narrowest),
        ("{lowest}", lowest),
    ];
    let named = PROVIDER.replace("{name}", &widget.name);
    let named = named.replace("{resized}", resized);
    let put =
        |provider: String, (name, number): (&str, u32)| provider.replace(name, &number.to_string());
    numbers.into_iter().fold(named, put)
}

fn cells(size: Size) -> [u32; 2] {
    match size {
        Size::Small => [2, 2],
        Size::Medium => [4, 2],
        Size::Large => [4, 4],
    }
}

// The least that so many cells of a home screen have.
fn points(cells: u32) -> u32 {
    70 * cells - 30
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::languages::tests::languages;
    use crate::project::tests::project;
    use crate::widgets::tests::tide;

    #[test]
    fn a_widget_is_pulled_only_to_the_sizes_that_it_has() {
        let resized = |sizes: &[Size]| {
            let sizes = sizes.to_vec();
            let provider = provider(&Widget { sizes, ..tide() });
            assert!(!provider.contains('{'), "{provider}");
            let mode = provider.split("resizeMode=\"").nth(1).expect("a mode");
            mode.split('"').next().expect("its end").to_owned()
        };
        let [small, medium, large] = [Size::Small, Size::Medium, Size::Large];
        assert_eq!(resized(&[small]), "none");
        assert_eq!(resized(&[medium, small]), "horizontal");
        assert_eq!(resized(&[medium, large]), "vertical");
        assert_eq!(resized(&[small, medium, large]), "horizontal|vertical");
        let first = provider(&Widget {
            sizes: vec![medium, small],
            ..tide()
        });
        assert!(first.contains("targetCellWidth=\"4\"") && first.contains("minWidth=\"250dp\""));
        assert!(first.contains("minResizeWidth=\"110dp\""));
    }

    #[test]
    fn android_has_a_class_and_the_words_of_each_widget() {
        let folder = std::env::temp_dir().join(format!("aratu-receivers-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let mut project = project("boats");
        assert!(!write_resources(&project, &folder.join("res")).expect("none"));
        assert_eq!(receivers(&project), "");
        project.languages = languages(&["en", "pt-BR"]);
        let key = "widget_tide_title";
        let titles = ["Next tide", "Próxima maré"].map(String::from).to_vec();
        project.languages.said.insert(key.into(), titles);
        project.widgets = vec![Widget {
            title: key.into(),
            ..tide()
        }];
        assert!(write_resources(&project, &folder.join("res")).expect("one"));
        let read = |file: &str| fs::read_to_string(folder.join(file)).expect("a file");
        let in_portuguese = read("res/values-b+pt+BR/widgets.xml");
        assert!(in_portuguese.contains("\"widget_tide_title\">Próxima maré<"));
        assert!(in_portuguese.contains("\"widget_tide_about\">When it comes, and how high<"));
        assert!(read("res/values/widgets.xml").contains(">Next tide<"));
        let classes = write_classes(&project, &folder.join("java")).expect("a class");
        assert!(classes[0].ends_with("dev/aratu/widgets/Widget_tide.java"));
        assert!(read("java/dev/aratu/widgets/Widget_tide.java").contains("class Widget_tide "));
        assert!(receivers(&project).contains("android:name=\"dev.aratu.widgets.Widget_tide\""));
        fs::remove_dir_all(folder).expect("the folder of this test");
    }
}
