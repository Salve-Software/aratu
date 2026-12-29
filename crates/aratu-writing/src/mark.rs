//! The styles that letters have.

use std::rc::Rc;

use crate::html::tokens::Tag;

/// A style of letters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Underline,
    Strike,
    Code,
    Highlight,
    /// A link to an address.
    Link(Rc<str>),
}

impl Mark {
    /// A link to this address.
    pub fn link(address: &str) -> Self {
        Self::Link(address.into())
    }

    pub(crate) fn is_like(&self, other: &Self) -> bool {
        self == other || matches!((self, other), (Self::Link(_), Self::Link(_)))
    }

    pub(crate) fn of_tag(tag: &Tag<'_>) -> Option<Self> {
        match tag.name.as_str() {
            "a" => tag.attribute("href").map(|address| Self::link(&address)),
            name => Self::of_name(name),
        }
    }

    pub(crate) fn of_name(name: &str) -> Option<Self> {
        Some(match name {
            "b" | "strong" => Self::Bold,
            "i" | "em" => Self::Italic,
            "u" | "ins" => Self::Underline,
            "s" | "del" | "strike" => Self::Strike,
            "code" | "tt" | "kbd" => Self::Code,
            "mark" => Self::Highlight,
            "a" => Self::link(""),
            _ => return None,
        })
    }

    fn flag(&self) -> Option<u8> {
        Some(match self {
            Self::Bold => 1,
            Self::Italic => 2,
            Self::Underline => 4,
            Self::Strike => 8,
            Self::Code => 16,
            Self::Highlight => 32,
            Self::Link(_) => return None,
        })
    }
}

// What stands for something, such as a person, keeps its letters together and is no style of others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Style {
    flags: u8,
    pub(crate) link: Option<Rc<str>>,
    pub(crate) stands_for: Option<Rc<str>>,
}

impl Style {
    pub(crate) const PLAIN: Self = Self {
        flags: 0,
        link: None,
        stands_for: None,
    };

    pub(crate) fn standing_for(id: &str) -> Self {
        Self {
            stands_for: Some(id.into()),
            ..Self::default()
        }
    }

    pub(crate) fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn has(&self, mark: &Mark) -> bool {
        match mark {
            Mark::Link(address) => self.link.as_ref() == Some(address),
            _ => mark.flag().is_some_and(|flag| self.flags & flag != 0),
        }
    }

    pub(crate) fn set(&mut self, mark: &Mark, is_on: bool) {
        match (mark, mark.flag()) {
            (Mark::Link(address), _) => self.link = is_on.then(|| Rc::clone(address)),
            (_, Some(flag)) if is_on => self.flags |= flag,
            (_, Some(flag)) => self.flags &= !flag,
            (_, None) => {}
        }
    }

    pub(crate) fn of_what_follows(&self) -> Self {
        Self {
            flags: self.flags,
            ..Self::default()
        }
    }

    pub(crate) fn goes_on_with(&self, next: &Self) -> bool {
        self.flags == next.flags && self.links_on_with(next)
    }

    // Two names that stand for the same are still two.
    pub(crate) fn links_on_with(&self, next: &Self) -> bool {
        let is_one = match (&self.stands_for, &next.stands_for) {
            (None, None) => true,
            (Some(one), Some(other)) => Rc::ptr_eq(one, other),
            _ => false,
        };
        is_one && self.link == next.link
    }
}
