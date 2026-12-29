//! Addresses as a browser reads them.

const DEFAULT_PORTS: [(&str, u16); 2] = [("http", 80), ("https", 443)];

fn default_port(scheme: &str) -> Option<u16> {
    let mut known = DEFAULT_PORTS.into_iter();
    known
        .find(|(name, _)| *name == scheme)
        .map(|(_, port)| port)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Address {
    scheme: String,
    host: Option<String>,
    port: Option<u16>,
    path: String,
    query: String,
}

impl Address {
    fn read(text: &str) -> Option<Self> {
        let text = text.split('#').next()?;
        let (place, query) = text.split_at(text.find('?').unwrap_or(text.len()));
        let is_odd = |letter: char| letter.is_control() || letter.is_whitespace() || letter == '\\';
        if place.contains(is_odd) {
            return None;
        }
        let (scheme, rest) = place.split_once(':')?;
        let is_of_scheme = |letter: char| letter.is_ascii_alphanumeric() || "+-.".contains(letter);
        if !scheme.starts_with(|first: char| first.is_ascii_alphabetic())
            || !scheme.chars().all(is_of_scheme)
        {
            return None;
        }
        let scheme = scheme.to_ascii_lowercase();
        let Some(rest) = rest.strip_prefix("//") else {
            return Some(Self {
                scheme,
                host: None,
                port: None,
                path: rest.to_owned(),
                query: query.to_owned(),
            });
        };
        let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let (_, server) = authority.rsplit_once('@').unwrap_or(("", authority));
        let (host, port) = split_port(server)?;
        Some(Self {
            host: Some(host.to_ascii_lowercase()),
            port: port.or_else(|| default_port(&scheme)),
            path: if path.is_empty() { "/" } else { path }.to_owned(),
            query: query.to_owned(),
            scheme,
        })
    }
}

fn split_port(server: &str) -> Option<(&str, Option<u16>)> {
    let after_host = server.find(']').map_or(0, |bracket| bracket + 1);
    let Some(colon) = server[after_host..].find(':') else {
        return Some((server, None));
    };
    let (host, port) = server.split_at(after_host + colon);
    match &port[1..] {
        "" => Some((host, None)),
        port => Some((host, Some(port.parse().ok()?))),
    }
}

pub(crate) fn is_same_page(one: &str, other: &str) -> bool {
    let without_place = |address: &str| address.split('#').next().map(str::to_owned);
    without_place(one) == without_place(other)
        || Address::read(one).is_some_and(|one| Some(one) == Address::read(other))
}

pub(crate) fn is_same_site(one: &str, other: &str) -> bool {
    let site = |address| Address::read(address).map(|it| (it.scheme, it.host, it.port));
    site(one).is_some_and(|one| Some(one) == site(other))
}

pub(crate) fn is_of_the_web(address: &str) -> bool {
    Address::read(address).is_some_and(|address| default_port(&address.scheme).is_some())
}

pub(crate) fn address_of_link(page: &str, link: &str) -> String {
    let page = page.split('#').next().unwrap_or_default();
    let place = page.split('?').next().unwrap_or_default();
    let host = place.find("://").map(|colon| colon + 3);
    let Some(host) = host.filter(|_| Address::read(link).is_none()) else {
        return link.to_owned();
    };
    let site = place[host..]
        .find('/')
        .map_or(place, |slash| &place[..host + slash]);
    if link.starts_with("//") {
        return format!("{}{link}", &place[..host - 2]);
    }
    let folder = place[site.len()..]
        .rfind('/')
        .map_or("/", |slash| &place[site.len()..=site.len() + slash]);
    let (path, rest) = link.split_at(link.find(['?', '#']).unwrap_or(link.len()));
    match path.chars().next() {
        None if rest.starts_with('?') => format!("{place}{rest}"),
        None => format!("{page}{rest}"),
        Some('/') => format!("{site}{path}{rest}"),
        Some(_) => format!(
            "{site}/{}{rest}",
            segments(&format!("{folder}{path}")).join("/")
        ),
    }
}

fn segments(path: &str) -> Vec<String> {
    let mut segments = Vec::new();
    for segment in path.strip_prefix('/').unwrap_or(path).split('/') {
        match segment {
            "." => {}
            ".." => drop(segments.pop()),
            segment => segments.push(segment.to_owned()),
        }
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_leads_from_its_page() {
        let page = "https://tides.example/help/low?day=7#top";
        for (link, address) in [
            ("https://boats.example/", "https://boats.example/"),
            ("my-app://signed-in?code=7", "my-app://signed-in?code=7"),
            ("mailto:ana@tides.example", "mailto:ana@tides.example"),
            ("//boats.example/a", "https://boats.example/a"),
            ("/done?a=/b", "https://tides.example/done?a=/b"),
            ("high", "https://tides.example/help/high"),
            ("../done", "https://tides.example/done"),
            ("?day=8", "https://tides.example/help/low?day=8"),
            ("#low", "https://tides.example/help/low?day=7#low"),
            ("", "https://tides.example/help/low?day=7"),
        ] {
            assert_eq!(address_of_link(page, link), address, "{link}");
        }
        assert_eq!(
            address_of_link("https://tides.example", "done"),
            "https://tides.example/done"
        );
        assert!(is_same_site(page, "https://tides.example:443/"));
        assert!(!is_same_site(page, "https://a.tides.example/"));
        assert!(is_of_the_web(page) && !is_of_the_web("mailto:ana@tides.example"));
    }

    #[test]
    fn a_page_is_the_same_however_its_address_is_written() {
        for (one, other) in [
            ("https://pay.example", "https://pay.example/"),
            ("https://PAY.example:443/a?b#c", "https://pay.example/a?b"),
            ("about:blank", "about:blank#top"),
        ] {
            assert!(is_same_page(one, other), "{one} {other}");
        }
        for (one, other) in [
            ("https://pay.example/a", "https://pay.example/A"),
            ("https://pay.example/?a", "https://pay.example/?b"),
            ("https://pay.example", "http://pay.example"),
            ("nothing", "nothing else"),
        ] {
            assert!(!is_same_page(one, other), "{one} {other}");
        }
    }
}
