use aratu::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    drawing::run(Arguments::from_env())
}
