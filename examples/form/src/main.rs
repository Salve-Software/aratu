use aratu_ui::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    form::run(Arguments::from_env())
}
