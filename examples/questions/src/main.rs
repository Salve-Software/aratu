use aratu_ui::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    questions::run(Arguments::from_env())
}
