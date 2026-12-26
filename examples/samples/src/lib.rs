//! What `aratu docs` prints with a topic: small samples, each in a file of its own.

mod samples;
#[cfg(test)]
mod tests;

use aratu::components::{Theme, list_row, page, separator};
use aratu::{Element, Error, Stack, column, scroll, stack};

use samples::SAMPLES;

aratu::main!(run);

pub fn run() -> Result<(), Error> {
    aratu::run(Theme::default().config(), app)
}

fn app() -> Element {
    let screens = Stack::saved("samples", None);
    stack(screens, move |sample: Option<usize>| match sample {
        None => overview(screens),
        Some(at) => (SAMPLES[at].build)(),
    })
}

fn overview(screens: Stack<Option<usize>>) -> Element {
    let row = move |at: usize| {
        let open = move || screens.push(Some(at));
        let row = list_row(SAMPLES[at].name).chevron().on_tap(open);
        column().child(row).child(separator())
    };
    let rows = scroll().children((0..SAMPLES.len()).map(row));
    page("Samples").filled_by(rows).into()
}
