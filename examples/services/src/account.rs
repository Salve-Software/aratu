//! Signing in with the browser of the system. The page is served by the app itself, in place of a
//! real one.

use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

use aratu::auth::sign_in;
use aratu::components::{caption, list_row};
use aratu::system::secret;
use aratu::{Element, resumable};

use crate::{Message, section};

const SCHEME: &str = "aratu-services";
const PAGE: &str = "<!doctype html><meta name=viewport content='width=device-width'>
<title>Sign in</title><body style='font: 20px system-ui; padding: 24px'>
<h1>Sign in</h1><p><a href='aratu-services://signed-in?user=Ana'>Continue as Ana</a>";

pub(crate) fn section_with(message: Message) -> Element {
    let user = secret("user");
    let enter = resumable("sign in", move || async move {
        let Ok(page) = serve_page() else {
            return message.set(Some("The page cannot be served".into()));
        };
        match sign_in(&page, SCHEME).await {
            Some(link) => user.set(link.split_once("user=").map(|(_, user)| user.into())),
            None => message.set(Some("Not signed in".into())),
        }
    });
    let act = move || {
        if user.get_untracked().is_some() {
            user.set(None);
        } else {
            enter.start();
        }
    };
    let title = move || {
        let is_signed_in = user.with(Option::is_some);
        if is_signed_in { "Sign out" } else { "Sign in" }.to_owned()
    };
    let name = caption(move || user.get().unwrap_or_default());
    let row = list_row(title).trailing(name).on_tap(act);
    section("Account", [row.into()])
}

fn serve_page() -> io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = answer(stream);
        }
    });
    Ok(format!("http://{address}/"))
}

fn answer(mut stream: TcpStream) -> io::Result<()> {
    let request = BufReader::new(stream.try_clone()?);
    let _headers: Vec<String> = request
        .lines()
        .map_while(Result::ok)
        .take_while(|line| !line.is_empty())
        .collect();
    let length = PAGE.len();
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {length}\r\n\
         Connection: close\r\n\r\n{PAGE}"
    )
}
