use aratu::prelude::*;

fn page() -> Element {
    VStack()
        .padding(16.0)
        .child(title("Tides"))
        .child(HStack().gap(8.0).child(body("High")).child(body("Noon")))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
