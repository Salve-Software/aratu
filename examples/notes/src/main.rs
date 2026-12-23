use aratu::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    notes::run(Arguments::from_env())
}
