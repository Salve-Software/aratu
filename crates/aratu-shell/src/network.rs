/// Tells whether there is a network, soon and each time that it changes, from another thread. Called
/// once in a process. Linux and Windows tell nothing.
pub fn watch_network(tell: fn(bool)) {
    #[cfg(target_vendor = "apple")]
    aratu_metal::net::monitor::watch(tell);
    #[cfg(target_os = "android")]
    aratu_android::net::monitor::watch(tell);
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    let _ = tell;
}
