use aratu::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    masks::run(Arguments::from_env())
}
