use aratu::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    components::run(Arguments::from_env())
}
