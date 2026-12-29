//! Addresses as a browser reads them, and the places that an app names. What is not understood is in no
//! place.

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
        let is_odd = |letter: char| letter <= ' ' || letter == '\\';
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

pub(crate) fn has_host(address: &str) -> bool {
    Address::read(address).is_some_and(|address| address.host.is_some())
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

#[derive(Clone, Debug, PartialEq, Eq)]
struct Host {
    name: String,
    is_for_subdomains: bool,
}

impl Host {
    fn has(&self, host: &str) -> bool {
        if !self.is_for_subdomains {
            return host == self.name;
        }
        let before = host.strip_suffix(&self.name);
        before.is_some_and(|before| before.len() > 1 && before.ends_with('.'))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    scheme: String,
    host: Option<Host>,
    port: Option<u16>,
    path: Vec<String>,
}

impl Place {
    pub(crate) fn read_site(text: &str) -> Result<Self, &'static str> {
        let site = Self::read(text)?;
        if site.host.is_none() || default_port(&site.scheme).is_none() {
            return Err("only a site of the web says something, such as `https://tides.example`");
        }
        if !site.path.is_empty() {
            return Err("all of a site says something or nothing of it, so leave out the path");
        }
        Ok(site)
    }

    pub(crate) fn read(text: &str) -> Result<Self, &'static str> {
        if text.contains(['?', '#']) {
            return Err("what follows a `?` or a `#` does not count, so leave it out");
        }
        let address = Address::read(text).ok_or(
            "it begins with a scheme and has no spaces, as `https://pay.example` or `my-app://signed-in`",
        )?;
        let name = address.host.unwrap_or_default();
        let (is_for_subdomains, name) = match name.strip_prefix("*.") {
            Some(domain) => (true, domain.to_owned()),
            None => (false, name),
        };
        if name.contains('*') {
            return Err("a `*` stands for what is before a domain, as in `https://*.pay.example`");
        }
        if !name.is_ascii() {
            return Err("a browser writes this name in letters of ASCII, as `xn--…`");
        }
        let mut path = segments(&address.path);
        if path.last().is_some_and(String::is_empty) {
            path.pop();
        }
        Ok(Self {
            scheme: address.scheme,
            host: Some(Host {
                name,
                is_for_subdomains,
            })
            .filter(|host| !host.name.is_empty()),
            port: address.port,
            path,
        })
    }

    #[cfg_attr(
        not(any(target_os = "android", test)),
        expect(dead_code, reason = "only Android wants the sites as texts")
    )]
    pub(crate) fn site(&self) -> String {
        let host = self.host.as_ref().map_or("", |host| &host.name);
        let is_for_subdomains = self
            .host
            .as_ref()
            .is_some_and(|host| host.is_for_subdomains);
        let subdomains = if is_for_subdomains { "*." } else { "" };
        let port = self
            .port
            .filter(|port| Some(*port) != default_port(&self.scheme));
        let port = port.map_or_else(String::new, |port| format!(":{port}"));
        format!("{}://{subdomains}{host}{port}", self.scheme)
    }

    pub(crate) fn has(&self, address: &str) -> bool {
        Address::read(address).is_some_and(|address| {
            self.scheme == address.scheme
                && self.port == address.port
                && self.has_host(address.host.as_deref())
                && self.has_path(&address.path)
        })
    }

    fn has_host(&self, host: Option<&str>) -> bool {
        match &self.host {
            Some(own) => host.is_some_and(|host| own.has(host)),
            None => self.path.is_empty() || host.is_none_or(str::is_empty),
        }
    }

    // A server may take `%2e%2e%2f` for the `../` that a browser has resolved, so both ways have to lead there.
    fn has_path(&self, path: &str) -> bool {
        let is_under = |path: &str| segments(path).starts_with(&self.path);
        self.path.is_empty() || is_under(path) && is_under(&unhidden(path))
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

fn unhidden(path: &str) -> String {
    let hidden = [("%2e", "."), ("%2f", "/"), ("%5c", "/")];
    hidden
        .into_iter()
        .fold(path.to_owned(), |path, (code, letter)| {
            path.replace(code, letter)
                .replace(&code.to_ascii_uppercase(), letter)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_in(place: &str, address: &str) -> bool {
        Place::read(place).expect(place).has(address)
    }

    #[test]
    fn a_site_has_all_of_its_pages() {
        for address in [
            "https://pay.example",
            "https://pay.example/",
            "HTTPS://PAY.example:443/cards?next=https://evil.example#top",
            "https://ana:secret@pay.example/cards",
        ] {
            assert!(is_in("https://pay.example", address), "{address}");
            assert!(is_in("https://pay.example/", address), "{address}");
        }
    }

    #[test]
    fn what_only_looks_like_a_site_is_not_it() {
        for address in [
            "https://pay.example.evil.example",
            "https://evil.example/pay.example",
            "https://evilpay.example",
            "https://pay.example@evil.example",
            "https://pay.example:443@evil.example/",
            "https://evil.example?@pay.example/",
            "https://evil.example#@pay.example/",
            "https://evil.example\\@pay.example/",
            "https://pay.example\\.evil.example/",
            "https://pay.example%2eevil.example/",
            "https://pay.example%00.evil.example/",
            "https://pay.example\u{3002}evil.example/",
            "https://pay.example:443:443/",
            "https://a:b@c@evil.example/",
            "https://pay.example./",
            "https://pay.example:8443/",
            "https://pay.example:99999/",
            "https://a.pay.example/",
            "https://\tpay.example/",
            "http://pay.example/",
            "https:pay.example/",
            "https:///pay.example/",
            "pay.example",
            "",
        ] {
            assert!(!is_in("https://pay.example", address), "{address}");
        }
    }

    #[test]
    fn a_star_stands_for_subdomains_and_not_for_the_domain() {
        let place = "https://*.pay.example";
        assert!(is_in(place, "https://a.pay.example/x"));
        assert!(is_in(place, "https://a.b.pay.example"));
        for address in [
            "https://pay.example",
            "https://.pay.example",
            "https://evilpay.example",
            "https://a.pay.example.evil.example",
            "http://a.pay.example",
        ] {
            assert!(!is_in(place, address), "{address}");
        }
    }

    #[test]
    fn a_port_is_the_usual_one_unless_it_is_named() {
        assert!(is_in("http://localhost", "http://localhost:80/"));
        assert!(is_in("http://localhost:8123", "http://localhost:8123/a"));
        assert!(!is_in("http://localhost:8123", "http://localhost/a"));
        assert!(is_in("https://[::1]:8123", "https://[::1]:8123/a"));
        assert!(!is_in("https://[::1]", "https://[::1]:8123/a"));
    }

    #[test]
    fn a_path_counts_up_to_a_slash() {
        let place = "https://shop.example/done";
        for address in [
            "https://shop.example/done",
            "https://shop.example/done/",
            "https://shop.example/done?order=7",
            "https://shop.example/done/7#top",
            "https://shop.example/a/../done",
            "https://shop.example/done/a%2Fb",
        ] {
            assert!(is_in(place, address), "{address}");
            assert!(is_in("https://shop.example/done/", address), "{address}");
        }
        for address in [
            "https://shop.example/",
            "https://shop.example/doner",
            "https://shop.example/done-not",
            "https://shop.example/Done",
            "https://shop.example//done",
            "https://shop.example/done/../other",
            "https://shop.example/done/..",
            "https://shop.example/done/%2e%2E/other",
            "https://shop.example/done/..%2Fother",
            "https://shop.example/done/..%5cother",
        ] {
            assert!(!is_in(place, address), "{address}");
        }
    }

    #[test]
    fn an_app_has_addresses_of_its_own() {
        let place = "my-app://signed-in";
        assert!(is_in(place, "my-app://signed-in?code=4/0Ab"));
        assert!(is_in(place, "MY-APP://Signed-In/#code=7"));
        assert!(!is_in(place, "my-app://signed-out"));
        assert!(!is_in(place, "my-app-too://signed-in"));
        for place in ["my-app:", "my-app://"] {
            assert!(is_in(place, "my-app://signed-in?code=7"), "{place}");
            assert!(is_in(place, "my-app:done"), "{place}");
        }
        assert!(is_in("example.app:/done", "example.app:/done?code=7"));
        assert!(!is_in("example.app:/done", "example.app://other/done"));
    }

    #[test]
    fn what_is_no_place_says_why() {
        for (text, why) in [
            ("pay.example", "scheme"),
            ("", "scheme"),
            ("https://pay.example/a b", "scheme"),
            ("https://pay.example/done?order=7", "`?`"),
            ("https://pay.*", "`*`"),
            ("https://a.*.example", "`*`"),
            ("https://bücher.example", "xn--"),
        ] {
            let error = Place::read(text).expect_err(text);
            assert!(error.contains(why), "{text}: {error}");
        }
    }

    #[test]
    fn a_whole_site_says_something_or_nothing_of_it() {
        for (text, site) in [
            ("https://Tides.example/", "https://tides.example"),
            ("https://tides.example:443", "https://tides.example"),
            ("http://localhost:8123", "http://localhost:8123"),
            ("https://*.tides.example", "https://*.tides.example"),
        ] {
            assert_eq!(Place::read_site(text).expect(text).site(), site);
        }
        for text in [
            "https://tides.example/help",
            "my-app://",
            "https://",
            "tides.example",
        ] {
            assert!(Place::read_site(text).is_err(), "{text}");
        }
    }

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
        assert!(has_host(page) && has_host("file:///help.html"));
        for address in [
            "",
            "about:blank",
            "data:,low",
            "blob:https://tides.example/7",
        ] {
            assert!(!has_host(address), "{address}");
        }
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
