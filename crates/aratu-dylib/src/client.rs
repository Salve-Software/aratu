//! Receives the new versions of the app from `aratu run` and loads them.

use std::cell::RefCell;
use std::env;
use std::fs;
use std::net::{Shutdown, TcpStream};
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;

use aratu_dev::{ADDRESS_VARIABLE, FromApp, ToApp};
use libloading::Library;

use crate::{inspector, problem};

const ENTRY_POINT: &[u8] = b"aratu_main";

type EntryPoint = fn() -> Result<(), String>;

thread_local! {
    static TOOL: RefCell<Option<TcpStream>> = const { RefCell::new(None) };
}

pub(crate) struct Connection {
    stream: TcpStream,
    is_app_over: Arc<AtomicBool>,
}

// The process can go on after the app, as when it panics on Android.
impl Drop for Connection {
    fn drop(&mut self) {
        self.is_app_over.store(true, Ordering::Relaxed);
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

pub(crate) fn connect() -> Option<Connection> {
    static IS_CONNECTED: AtomicBool = AtomicBool::new(false);
    let address = env::var(ADDRESS_VARIABLE).ok()?;
    if IS_CONNECTED.swap(true, Ordering::Relaxed) {
        return None;
    }
    let connected = receive_from(&address, close_orphan_window);
    if let Err(error) = &connected {
        eprintln!("cannot connect to `aratu run` at {address}: {error}");
    }
    connected.ok()
}

pub(crate) fn tell(message: &FromApp) {
    TOOL.with_borrow_mut(|tool| {
        if let Some(tool) = tool {
            let _ = message.write_to(tool);
        }
    });
}

fn close_orphan_window() {
    if !cfg!(any(target_os = "ios", target_os = "android")) {
        process::exit(0);
    }
}

fn receive_from(
    address: &str,
    mut on_tool_closed: impl FnMut() + 'static,
) -> std::io::Result<Connection> {
    let mut stream = TcpStream::connect(address)?;
    stream.set_nodelay(true)?;
    TOOL.set(Some(stream.try_clone()?));
    let is_app_over = Arc::new(AtomicBool::new(false));
    let connection = Connection {
        stream: stream.try_clone()?,
        is_app_over: Arc::clone(&is_app_over),
    };
    let closed = aratu_ui::listen(move |()| on_tool_closed());
    let messages = aratu_ui::listen(move |message| match message {
        ToApp::Library(library) => {
            problem::hide();
            load(&library, |result| {
                tell(&result.map_or_else(FromApp::Failed, |()| FromApp::Reloaded));
            });
        }
        ToApp::BuildErrors(errors) => problem::show(errors),
        ToApp::ToggleInspector => inspector::toggle(),
    });
    thread::Builder::new()
        .name("aratu-reload".into())
        .spawn(move || {
            while let Ok(message) = ToApp::read_from(&mut stream) {
                messages.send(message);
            }
            if !is_app_over.load(Ordering::Relaxed) {
                closed.send(());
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::net::TcpListener;
    use std::rc::Rc;
    use std::time::Duration;

    use aratu_ui::{Headless, text};

    use super::*;

    struct App {
        headless: Headless,
        tool: TcpStream,
        connection: Connection,
        is_closed: Rc<Cell<bool>>,
    }

    fn app_connected_to_a_tool() -> App {
        let headless = Headless::new(100.0, 100.0, 1.0, || text("App"));
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = listener.local_addr().expect("its address").to_string();
        let is_closed = Rc::new(Cell::new(false));
        let closed = Rc::clone(&is_closed);
        let connection = receive_from(&address, move || closed.set(true));
        App {
            headless,
            tool: listener.accept().expect("the app").0,
            connection: connection.expect("a connection"),
            is_closed,
        }
    }

    #[test]
    fn the_app_knows_when_the_tool_is_gone() {
        let mut app = app_connected_to_a_tool();
        app.headless.settle();
        assert!(!app.is_closed.get());
        drop(app.tool);
        for _ in 0..500 {
            thread::sleep(Duration::from_millis(2));
            app.headless.advance(0.01);
            if app.is_closed.get() {
                return;
            }
        }
        panic!("the app did not notice");
    }

    #[test]
    fn an_app_that_ends_first_does_not_wait_for_the_tool() {
        let App {
            mut headless,
            tool: _tool,
            connection,
            is_closed,
        } = app_connected_to_a_tool();
        drop(connection);
        thread::sleep(Duration::from_millis(50));
        headless.advance(0.01);
        assert!(!is_closed.get());
    }
}
