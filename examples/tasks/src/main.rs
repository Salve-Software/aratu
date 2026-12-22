use aratu_ui::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    tasks::run(Arguments::from_env())
}
