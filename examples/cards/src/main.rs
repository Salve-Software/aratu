use aratu::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    cards::run(Arguments::from_env())
}
