use aratu::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    article::run(Arguments::from_env())
}
