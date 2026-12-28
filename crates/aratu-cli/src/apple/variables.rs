//! The files of an extension are often from Xcode, which writes the name of a value as `$(NAME)`.

use anyhow::{Context, Result};
use plist::Value;

pub(super) type Values<'a> = [(&'a str, &'a str)];

pub(super) fn fill(value: Value, values: &Values) -> Result<Value> {
    Ok(match value {
        Value::String(text) => fill_text(&text, values)?.into(),
        Value::Array(all) => {
            let all = all.into_iter().map(|value| fill(value, values));
            Value::Array(all.collect::<Result<_>>()?)
        }
        Value::Dictionary(all) => {
            let all = all.into_iter();
            let all = all.map(|(key, value)| Ok((key, fill(value, values)?)));
            Value::Dictionary(all.collect::<Result<_>>()?)
        }
        other => other,
    })
}

fn fill_text(text: &str, values: &Values) -> Result<String> {
    let mut parts = text.split("$(");
    let mut whole = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (name, rest) = part.split_once(')').context("`$(` without its `)`")?;
        let value = values.iter().find(|(known, _)| *known == name);
        let (_, value) =
            value.with_context(|| format!("write the value of $({name}) in its place"))?;
        whole.push_str(value);
        whole.push_str(rest);
    }
    Ok(whole)
}

#[cfg(test)]
mod tests {
    use plist::Dictionary;

    use super::*;

    #[test]
    fn a_name_between_parentheses_becomes_its_value_wherever_it_is() {
        let values = [("MODULE", "Notes"), ("TEAM", "")];
        let mut inside = Dictionary::new();
        inside.insert("Class".into(), "$(MODULE).Service".into());
        let groups = vec!["$(TEAM)a.$(MODULE)".into(), 7.into()];
        inside.insert("Groups".into(), Value::Array(groups));
        let filled = fill(Value::Dictionary(inside), &values).expect("known names");
        let filled = filled.as_dictionary().expect("the same kind");
        assert_eq!(filled["Class"].as_string(), Some("Notes.Service"));
        let groups = filled["Groups"].as_array().expect("the same kind");
        assert_eq!(groups, &["a.Notes".into(), Value::from(7)]);
        let refused = fill("$(NOBODY)".into(), &values).expect_err("no such name");
        assert!(refused.to_string().contains("$(NOBODY)"));
        assert!(fill("$(MODULE".into(), &values).is_err());
    }
}
