use aratu_ui::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    search::run(Arguments::from_env())
}
