//! Receives the new versions of the app from `aratu run` and loads them.

use std::env;
use std::fs;
use std::net::{Shutdown, TcpStream};
use std::process;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;

use aratu_dev::{ADDRESS_VARIABLE, FromApp, ToApp};
use libloading::Library;

const ENTRY_POINT: &[u8] = b"aratu_main";

type EntryPoint = fn() -> Result<(), String>;

pub(crate) struct Connection(TcpStream);

// The process can go on after the app, as when it panics on Android.
impl Drop for Connection {
    fn drop(&mut self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

pub(crate) fn connect() -> Option<Connection> {
    static IS_CONNECTED: AtomicBool = AtomicBool::new(false);
    let address = env::var(ADDRESS_VARIABLE).ok()?;
    if IS_CONNECTED.swap(true, Ordering::Relaxed) {
        return None;
    }
    let connected = receive_from(&address);
    if let Err(error) = &connected {
        eprintln!("cannot connect to `aratu run` at {address}: {error}");
    }
    connected.ok()
}

fn receive_from(address: &str) -> std::io::Result<Connection> {
    let mut stream = TcpStream::connect(address)?;
    stream.set_nodelay(true)?;
    let answers = stream.try_clone()?;
    let connection = Connection(stream.try_clone()?);
    let versions = aratu_ui::listen(move |library: Vec<u8>| {
        let answers = answers.try_clone();
        load(&library, move |result| {
            let answer = result.map_or_else(FromApp::Failed, |()| FromApp::Reloaded);
            if let Ok(mut answers) = answers {
                let _ = answer.write_to(&mut answers);
            }
        });
    });
    thread::Builder::new()
        .name("aratu-reload".into())
        .spawn(move || {
            while let Ok(ToApp::Library(bytes)) = ToApp::read_from(&mut stream) {
                versions.send(bytes);
            }
        })?;
    Ok(connection)
}

fn load(library: &[u8], on_done: impl FnOnce(Result<(), String>) + 'static) {
    match open(library) {
        Ok(entry) => aratu_ui::reload(entry, on_done),
        Err(error) => on_done(Err(error.to_string())),
    }
}

// The library is never closed, as the running app can have closures and values of any version.
fn open(library: &[u8]) -> Result<EntryPoint, Box<dyn std::error::Error>> {
    static VERSION: AtomicU32 = AtomicU32::new(1);
    let version = VERSION.fetch_add(1, Ordering::Relaxed);
    let name = format!(
        "aratu-{}-{version}{}",
        process::id(),
        env::consts::DLL_SUFFIX
    );
    let path = env::temp_dir().join(name);
    fs::write(&path, library)?;
    // SAFETY: `aratu run` built it from the code of this app, which has no initializers of its own.
    let library = unsafe { Library::new(&path) };
    let _ = fs::remove_file(&path);
    let library = library?;
    // SAFETY: `reload_entry!` defines it with this type, and the same compiler built both.
    let entry = unsafe { *library.get::<EntryPoint>(ENTRY_POINT)? };
    std::mem::forget(library);
    Ok(entry)
}
