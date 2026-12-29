//! What a page is loaded from, which is found again by its address.

use std::sync::Arc;

use aratu_ui::net::{Method, Request};

use crate::address::is_same_page;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Request(Request),
    Html {
        html: Arc<str>,
        address: Option<String>,
    },
}

impl Source {
    // Android has `loadUrl` with headers and `postUrl` with a form, and no other way.
    pub(crate) fn asking(request: Request) -> Result<Self, &'static str> {
        let is_kind_of_form = |(name, value): &(String, String)| {
            name.eq_ignore_ascii_case("Content-Type")
                && value == "application/x-www-form-urlencoded"
        };
        let can_be_asked = match request.method {
            Method::Get => request.body.is_empty(),
            Method::Post => {
                let is_form = matches!(&request.headers[..], [kind] if is_kind_of_form(kind));
                is_form && request.body.is_ascii()
            }
            _ => false,
        };
        if can_be_asked && !request.has_files() {
            return Ok(Self::Request(request));
        }
        Err(
            "a page is asked by `Request::get` with any headers, or by `Request::post` with a `form` and no \
             other header, for Android has no other way. What a server answers to another request is for \
             `fetch`, and `load_html` shows it",
        )
    }

    pub(crate) fn text(html: String, address: Option<String>) -> Self {
        let html = html.into();
        Self::Html { html, address }
    }

    pub(crate) fn address(&self) -> Option<&str> {
        match self {
            Self::Request(request) => Some(&request.url),
            Self::Html { address, .. } => address.as_deref(),
        }
    }

    pub(crate) fn is_text(&self) -> bool {
        matches!(self, Self::Html { .. })
    }

    pub(crate) fn place_in(&self, page: &Self) -> Option<&str> {
        let Self::Request(Request { method, url, .. }) = self else {
            return None;
        };
        let has_place = *method == Method::Get && url.contains('#');
        let is_in_page = || page.address().is_some_and(|own| is_same_page(own, url));
        (has_place && is_in_page()).then_some(url)
    }

    // A form is not sent again to show what came of it.
    pub(crate) fn shows(&self, url: &str) -> bool {
        let is_form = matches!(self, Self::Request(request) if request.method == Method::Post);
        !is_form && self.address().is_some_and(|own| is_same_page(own, url))
    }
}
