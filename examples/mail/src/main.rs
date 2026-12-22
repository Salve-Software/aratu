use aratu::Error;
use support::Arguments;

fn main() -> Result<(), Error> {
    mail::run(Arguments::from_env())
}
