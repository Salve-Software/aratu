use aratu::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    photo::run(Arguments::from_env())
}
