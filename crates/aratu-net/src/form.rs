//! What a user typed, and files, as a server takes them: in an address, and as the forms of the web.

use std::fmt::{Display, Write as _};
use std::hash::{BuildHasher, RandomState};

/// Returns a text as it may be in one part of an address, as in
/// `format!("https://tide.example/harbors/{}", encoded(name))`.
pub fn encoded(text: impl AsRef<str>) -> String {
    let text = text.as_ref();
    let mut written = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            written.push(char::from(byte));
        } else {
            let _a_string_takes_all = write!(written, "%{byte:02X}");
        }
    }
    written
}

/// A name and its value, or a reference to both.
pub trait Pair {
    #[doc(hidden)]
    fn encoded(self) -> String;
}

impl<N: AsRef<str>, V: Display> Pair for (N, V) {
    fn encoded(self) -> String {
        (&self).encoded()
    }
}

impl<N: AsRef<str>, V: Display> Pair for &(N, V) {
    fn encoded(self) -> String {
        format!("{}={}", encoded(&self.0), encoded(self.1.to_string()))
    }
}

pub(crate) fn joined<P: Pair>(pairs: impl IntoIterator<Item = P>) -> String {
    let pairs: Vec<String> = pairs.into_iter().map(Pair::encoded).collect();
    pairs.join("&")
}

pub(crate) fn add_to_address(url: &mut String, query: &str) {
    if query.is_empty() {
        return;
    }
    let end = url.find('#').unwrap_or(url.len());
    let before = &url[..end];
    let between = match before.find('?') {
        None => "?",
        Some(at) if at + 1 == end || before.ends_with('&') => "",
        Some(_) => "&",
    };
    url.insert_str(end, &format!("{between}{query}"));
}

const MULTIPART: &str = "multipart/form-data; boundary=";

pub(crate) fn boundary_in(kind: &str) -> Option<&str> {
    kind.strip_prefix(MULTIPART)
}

pub(crate) fn new_kind() -> String {
    format!("{MULTIPART}aratu-{:016x}", RandomState::new().hash_one(()))
}

// The body always ends as a whole form does, and the next part goes before that end. Returns where its
// content goes.
pub(crate) fn add_part(
    body: &mut Vec<u8>,
    boundary: &str,
    name: &str,
    file_name: Option<&str>,
) -> usize {
    let end = format!("--{boundary}--\r\n");
    body.truncate(body.len().saturating_sub(end.len()));
    let name = in_quotes(name);
    let about_the_file = file_name.map_or_else(String::new, |file_name| {
        let (name, kind) = (in_quotes(file_name), kind_of(file_name));
        format!("; filename=\"{name}\"\r\nContent-Type: {kind}")
    });
    let head = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"{about_the_file}\r\n\r\n"
    );
    body.extend_from_slice(head.as_bytes());
    let place = body.len();
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(end.as_bytes());
    place
}

fn in_quotes(name: &str) -> String {
    name.replace('"', "%22")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

fn kind_of(file_name: &str) -> &'static str {
    let ending = file_name.rsplit_once('.').map_or("", |(_, ending)| ending);
    match ending.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "zip" => "application/zip",
        "txt" => "text/plain",
        "csv" => "text/csv",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Request;

    #[test]
    fn a_text_goes_into_an_address_with_all_of_its_letters() {
        assert_eq!(encoded("low-tide_7.5~"), "low-tide_7.5~");
        assert_eq!(
            encoded("São João & co/?#+%"),
            "S%C3%A3o%20Jo%C3%A3o%20%26%20co%2F%3F%23%2B%25"
        );
    }

    #[test]
    fn what_is_searched_for_is_added_to_the_address() {
        let with = |url: &str| {
            Request::get(url)
                .query([("q", "low tide"), ("in", "a&b")])
                .url
        };
        let query = "q=low%20tide&in=a%26b";
        assert_eq!(
            with("https://a.example"),
            format!("https://a.example?{query}")
        );
        assert_eq!(
            with("https://a.example?"),
            format!("https://a.example?{query}")
        );
        assert_eq!(
            with("https://a.example?x=1"),
            format!("https://a.example?x=1&{query}")
        );
        assert_eq!(
            with("https://a.example/b#c"),
            format!("https://a.example/b?{query}#c")
        );
        let pages = vec![("page".to_owned(), 2)];
        let twice = Request::get("https://a.example").query(&pages).query(pages);
        let nothing = twice.query(Vec::<(String, u8)>::new());
        assert_eq!(nothing.url, "https://a.example?page=2&page=2");
    }

    #[test]
    fn a_form_is_sent_as_a_page_of_the_web_does() {
        let request = Request::post("https://a.example/token", "")
            .form([("grant_type", "authorization_code"), ("code", "a/b=")]);
        assert_eq!(request.body, b"grant_type=authorization_code&code=a%2Fb%3D");
        let kind = request
            .headers
            .iter()
            .find(|(name, _)| name == "Content-Type");
        let kind = kind.map(|(_, kind)| kind.as_str());
        assert_eq!(kind, Some("application/x-www-form-urlencoded"));
    }

    #[test]
    fn texts_and_files_are_parts_of_one_body() {
        let request = Request::post("https://a.example/boats", "")
            .part("name", "Tide \"II\"")
            .file("photo", "boat \"1\".JPG", [0xff, 0xd8, 0x0d, 0x0a])
            .file("log", "log", "low at six")
            .with_whole_body()
            .expect("bytes in memory");
        let [(name, kind)] = &request.headers[..] else {
            panic!("one header: {:?}", request.headers);
        };
        assert_eq!(name, "Content-Type");
        let boundary = boundary_in(kind).expect("a form with parts");
        let mut expected = Vec::new();
        for (head, content) in [
            ("name=\"name\"", &b"Tide \"II\""[..]),
            (
                "name=\"photo\"; filename=\"boat %221%22.JPG\"\r\nContent-Type: image/jpeg",
                &[0xff, 0xd8, 0x0d, 0x0a],
            ),
            (
                "name=\"log\"; filename=\"log\"\r\nContent-Type: application/octet-stream",
                b"low at six",
            ),
        ] {
            let head = format!("--{boundary}\r\nContent-Disposition: form-data; {head}\r\n\r\n");
            expected.extend_from_slice(head.as_bytes());
            expected.extend_from_slice(content);
            expected.extend_from_slice(b"\r\n");
        }
        expected.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        assert_eq!(
            String::from_utf8_lossy(&request.body),
            String::from_utf8_lossy(&expected)
        );

        let other = Request::post("https://a.example", "").part("name", "Tide");
        assert_ne!(other.headers[0].1, *kind, "no file can have it in it");
    }
}
