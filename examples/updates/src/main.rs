use aratu::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    updates::run(Arguments::from_env())
}
