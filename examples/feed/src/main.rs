use aratu_ui::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    feed::run(Arguments::from_env())
}
