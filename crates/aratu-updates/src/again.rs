//! An app that is open begins again with the update that waits for its next start, as `aratu run` has it begin with what
//! somebody changed. Its functions are others then, and Aratu and the window stay.

use std::mem;
use std::sync::atomic::Ordering;
use std::time::Instant;

use aratu_ui::reload;

use crate::Error;
use crate::began::{NEEDED_A_START, how, note_update, program};
use crate::look::set_waiting;
#[cfg(all(target_os = "android", feature = "entry"))]
use crate::natives::take_the_place;
use crate::proof::Proof;
use crate::start::{read, running, started};

const RUN: &str = if cfg!(target_vendor = "apple") {
    "_aratu_run"
} else {
    "aratu_run"
};

type Run = fn() -> Result<(), String>;

// Returns whether it does. One that changes more than the app itself needs a start, and so does the next one after it.
pub(crate) fn begin_again() -> Result<bool, Error> {
    let (began, started) = (Instant::now(), started().ok_or(Error::NotForThisApp)?);
    let installed = started.disk.state().and_then(|state| state.installed);
    let next = installed.filter(|number| running() != Some(*number));
    let (Some(number), Some(program)) = (next, program()) else {
        return Ok(false);
    };
    if how().load(Ordering::Relaxed) & NEEDED_A_START != 0 {
        return Ok(false);
    }
    let not_read = |error| Error::Disk(format!("update {number}: {error}"));
    let patch = read(&started.about, &started.disk, number).map_err(not_read)?;
    if patch.needs_a_start {
        return Ok(false);
    }
    // SAFETY: `begin` was told that the program is there, and the patch fits one that runs.
    let update = unsafe { patch.load(program) };
    let update = update.map_err(|error| Error::Disk(format!("update {number}: {error}")))?;
    let Some(run) = update.entry(RUN) else {
        return Ok(false);
    };
    if Proof::begin_again(&started.disk, how()).is_none() {
        return Ok(false);
    }
    #[cfg(all(target_os = "android", feature = "entry"))]
    take_the_place(crate::began::update(), &update);
    note_update(update);
    set_waiting(None);
    // SAFETY: `aratu::main!` defines it with this type, and the same compiler made both.
    let run = unsafe { mem::transmute::<u64, Run>(run) };
    reload(run, move |done| match done {
        Ok(()) => {
            let took = began.elapsed().as_secs_f32() * 1_000.0;
            println!("aratu: the app goes on with update {number}, after {took:.1} ms");
        }
        Err(error) => eprintln!("aratu: update {number} does not open: {error}"),
    });
    Ok(true)
}
