//! Whether there is a network, by `nw_path_monitor`. Foundation loads its framework in every app.

use std::ptr::NonNull;

use block2::{DynBlock, RcBlock};
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::runtime::AnyObject;

const UNSATISFIED: u32 = 2;

type Path = NonNull<AnyObject>;
type Monitor = NonNull<AnyObject>;

#[link(name = "Network", kind = "framework")]
unsafe extern "C" {
    fn nw_path_monitor_create() -> Monitor;
    fn nw_path_monitor_set_queue(monitor: Monitor, queue: NonNull<DispatchQueue>);
    fn nw_path_monitor_set_update_handler(monitor: Monitor, handler: &DynBlock<dyn Fn(Path)>);
    fn nw_path_monitor_start(monitor: Monitor);
    fn nw_path_get_status(path: Path) -> u32;
}

/// Tells whether there is a network, soon and each time that it changes, on a thread of the system.
pub fn watch(tell: fn(bool)) {
    // SAFETY: the monitor gives a path that is valid during the call.
    let has_route = |path| unsafe { nw_path_get_status(path) } != UNSATISFIED;
    let on_change = RcBlock::new(move |path| tell(has_route(path)));
    let queue = DispatchRetained::into_raw(DispatchQueue::new("aratu-network", None));
    // SAFETY: the monitor copies the block, and lives as long as the process, as its queue does.
    unsafe {
        let monitor = nw_path_monitor_create();
        nw_path_monitor_set_queue(monitor, queue);
        nw_path_monitor_set_update_handler(monitor, &on_change);
        nw_path_monitor_start(monitor);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc::{Sender, channel};
    use std::time::Duration;

    use super::*;

    static TOLD: Mutex<Option<Sender<bool>>> = Mutex::new(None);

    #[test]
    fn the_system_tells_soon_whether_there_is_a_network() {
        let (sender, told) = channel();
        TOLD.lock().expect("a healthy lock").replace(sender);
        watch(|is_there| {
            if let Some(told) = &*TOLD.lock().expect("a healthy lock") {
                told.send(is_there).expect("a test that waits");
            }
        });
        let word = told.recv_timeout(Duration::from_secs(5));
        assert!(word.is_ok(), "nobody told");
    }
}
