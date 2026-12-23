use aratu::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    services::run(Arguments::from_env())
}
