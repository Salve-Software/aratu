//! Runs functions of ARM64 that came as data, among those of the program. No memory becomes code for it.
#![expect(
    unsafe_code,
    reason = "code that came as data reads and writes the memory of the program"
)]
#![cfg_attr(
    not(target_arch = "aarch64"),
    expect(
        dead_code,
        reason = "another processor only looks at a program, and never begins it"
    )
)]

mod branch;
#[cfg_attr(not(target_arch = "aarch64"), path = "no_bridge.rs")]
mod bridge;
mod cpu;
mod decode;
mod memory;
mod op;
mod program;
#[cfg(all(test, target_arch = "aarch64", unix))]
mod tests;
mod vector;
mod whole;

pub use program::{Called, Function, Functions, Piece, Place, Program, Reference, Refused, Way};
