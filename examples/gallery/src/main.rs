use aratu::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    gallery::run(Arguments::from_env())
}
