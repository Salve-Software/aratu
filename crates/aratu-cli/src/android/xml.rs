//! XML as a tree, for the manifest of an SDK.

use anyhow::{Context, Result, bail};
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

const VERSION: XmlVersion = XmlVersion::Explicit1_0;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Element {
    pub(super) name: String,
    pub(super) attributes: Vec<(String, String)>,
    pub(super) children: Vec<Element>,
    pub(super) text: String,
}

impl Element {
    pub(super) fn read(xml: &str) -> Result<Self> {
        let mut reader = Reader::from_str(xml);
        let mut open = vec![Self::default()];
        loop {
            let event = reader.read_event()?;
            let around = open.last_mut().context("an element is closed twice")?;
            match event {
                Event::Start(start) => open.push(Self::begin(&start)?),
                Event::Empty(start) => around.children.push(Self::begin(&start)?),
                Event::End(_) => {
                    let mut done = open.pop().unwrap_or_default();
                    done.text = done.text.trim().into();
                    let around = open.last_mut().context("an element is closed twice")?;
                    around.children.push(done);
                }
                Event::Text(text) => around.text.push_str(&text.xml_content(VERSION)),
                Event::CData(text) => around.text.push_str(&text.xml_content(VERSION)),
                Event::GeneralRef(sign) => {
                    let name = sign.xml_content(VERSION);
                    let known = resolve_predefined_entity(&name).map(str::to_owned);
                    let letter = sign.resolve_char_ref()?.map(String::from);
                    around.text += &letter.or(known).unwrap_or_default();
                }
                Event::Eof => break,
                _ => {}
            }
        }
        match open.pop().map(|document| document.children) {
            Some(mut roots) if open.is_empty() && roots.len() == 1 => Ok(roots.remove(0)),
            _ => bail!("this is no XML with one element around the others"),
        }
    }

    fn begin(start: &BytesStart<'_>) -> Result<Self> {
        let mut element = Self {
            name: start.name().as_ref().into(),
            ..Self::default()
        };
        for attribute in start.attributes() {
            let attribute = attribute?;
            let value = attribute.normalized_value(VERSION)?.into_owned();
            let name = attribute.key.as_ref().into();
            element.attributes.push((name, value));
        }
        Ok(element)
    }

    pub(super) fn attribute(&self, name: &str) -> Option<&str> {
        let mut all = self.attributes.iter();
        let (_, value) = all.find(|(attribute, _)| attribute == name)?;
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = "<?xml version='1.0'?>\n<!-- Of a boat -->\n<manifest package=\"a.b\">\n  \
        <application android:label=\"Fish &amp; &quot;Co&quot;\">\n    <service android:name=\"One\" />\n  \
        </application>\n</manifest>";

    #[test]
    fn an_element_has_its_attributes_and_children() {
        let manifest = Element::read(MANIFEST).expect("a manifest");
        let application = &manifest.children[0];
        assert_eq!(manifest.attribute("package"), Some("a.b"));
        assert_eq!(
            application.attribute("android:label"),
            Some("Fish & \"Co\"")
        );
        assert_eq!(application.children.len(), 1);
    }

    #[test]
    fn a_text_is_that_of_the_element_itself() {
        let pom =
            "<project>\n<name> Tides &#38; <![CDATA[<boats>]]> &amp; co</name><url/></project>";
        let project = Element::read(pom).expect("a project");
        assert_eq!(project.children[0].text, "Tides & <boats> & co");
    }

    #[test]
    fn what_is_no_document_is_refused() {
        for wrong in ["", "text", "<a/><b/>", "<a>", "<a></b>", "</a>"] {
            assert!(Element::read(wrong).is_err(), "{wrong:?}");
        }
    }
}
