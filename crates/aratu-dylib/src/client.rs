//! Receives the new versions of the app from `aratu run` and loads them.

use std::env;
use std::fs;
use std::net::TcpStream;
use std::process;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use aratu_dev::{ADDRESS_VARIABLE, FromApp, ToApp};
use libloading::Library;

const ENTRY_POINT: &[u8] = b"aratu_main";

type EntryPoint = fn() -> Result<(), String>;

pub(crate) fn connect() {
    static CONNECTED: Once = Once::new();
    CONNECTED.call_once(|| {
        if let Ok(address) = env::var(ADDRESS_VARIABLE)
            && let Err(error) = receive_from(&address)
        {
            eprintln!("cannot connect to `aratu run` at {address}: {error}");
        }
    });
}

fn receive_from(address: &str) -> std::io::Result<()> {
    let mut stream = TcpStream::connect(address)?;
    stream.set_nodelay(true)?;
    let mut answers = stream.try_clone()?;
    let versions = aratu_ui::listen(move |library: Vec<u8>| {
        let answer = load(&library).map_or_else(FromApp::Failed, |()| FromApp::Reloaded);
        let _ = answer.write_to(&mut answers);
    });
    thread::Builder::new()
        .name("aratu-reload".into())
        .spawn(move || {
            while let Ok(ToApp::Library(bytes)) = ToApp::read_from(&mut stream) {
                versions.send(bytes);
            }
        })?;
    Ok(())
}

fn load(library: &[u8]) -> Result<(), String> {
    let entry = open(library).map_err(|error| error.to_string())?;
    aratu_ui::reload(entry)?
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
