mod screenshot;

use std::error::Error;
use std::path::PathBuf;

use support::Arguments;

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = Arguments::from_env();
    if let Some(path) = arguments.option::<PathBuf>("--screenshot") {
        return screenshot::save(&path, arguments);
    }
    rects::run(arguments)?;
    Ok(())
}
