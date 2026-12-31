//! Says whether the compiler makes a jump of a call that comes last in a function. It does so from the second level on.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(last_calls_are_jumps)");
    let level = std::env::var("OPT_LEVEL").unwrap_or_default();
    if !["0", "1"].contains(&&*level) {
        println!("cargo::rustc-cfg=last_calls_are_jumps");
    }
}
