use aratu_ui::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    browser::run(Arguments::from_env())
}
