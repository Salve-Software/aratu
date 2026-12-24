use aratu::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    chat::run(Arguments::from_env())
}
