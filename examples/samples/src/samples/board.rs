//! A board: jobs that are held and dragged from one list to another, and stay so on the disk.

use aratu::prelude::*;
use serde::{Deserialize, Serialize};

const STAGES: [&str; 3] = ["To do", "Under way", "Done"];
const TRASH: usize = STAGES.len();
const LIST_WIDTH: f32 = 260.0;
const GAP: f32 = 12.0;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Job {
    id: u32,
    name: String,
    boat: String,
}

type Jobs = Signal<[Vec<Job>; 3]>;

pub(crate) fn sample() -> Element {
    let jobs: Jobs = persisted("jobs", first_jobs());
    let board = Board::new(move |from: Slot<usize>, to: Slot<usize>| {
        jobs.update(|jobs| {
            let job = jobs[from.list].remove(from.index);
            if let Some(list) = jobs.get_mut(to.list) {
                list.insert(to.index, job);
            }
        });
    });
    let lists = [0, 1, 2].map(|stage| list_of_jobs(jobs, board, stage));
    let shelf = horizontal_scroll().snap_every(LIST_WIDTH + GAP).gap(GAP);
    let lists = shelf.padding(16.0).children(lists);
    let trash = show(move || board.held_over().is_some(), move || trash(board));
    let all = column().fill().child(lists.flex(1.0)).child(trash);
    page("Shipyard").filled_by(all).into()
}

fn trash(board: Board<usize>) -> Element {
    let is_over = move || board.held_over() == Some(TRASH);
    let color = move || {
        if is_over() {
            theme::danger()
        } else {
            theme::muted_text()
        }
    };
    let sign = icon(icons::DELETE).color(color).font_size(28.0);
    let place = row()
        .absolute()
        .bottom(16.0)
        .left(16.0)
        .right(16.0)
        .height(96.0);
    place
        .center()
        .radius(16.0)
        .background(theme::surface)
        .border(2.0, color)
        .transition(Transition::fade())
        .drop_zone(board, TRASH)
        .child(sign)
}

fn list_of_jobs(jobs: Jobs, board: Board<usize>, stage: usize) -> Element {
    let here = memo(move || jobs.with(|jobs| jobs[stage].clone()));
    let count = text(move || here.with(Vec::len)).color(theme::muted_text);
    let header = row().gap(8.0).padding(12.0);
    let is_over = move || board.held_over() == Some(stage);
    let color = move || {
        if is_over() {
            theme::border()
        } else {
            theme::field()
        }
    };
    column()
        .width(LIST_WIDTH)
        .shrink(0.0)
        .radius(16.0)
        .background(color)
        .child(header.child(text(STAGES[stage]).bold()).child(count))
        .child(
            list_of(here, |job| job.id, job_card)
                .reorderable_on(board, stage)
                .flex(1.0),
        )
}

fn job_card(job: Signal<Job>) -> Element {
    let boat = text(move || job.get().boat)
        .font_size(13.0)
        .color(theme::muted_text);
    let card = column().gap(4.0).padding(12.0).radius(10.0);
    let card = card
        .background(theme::surface)
        .child(text(move || job.get().name));
    let around = column().padding_horizontal(8.0).padding_vertical(4.0);
    around.child(card.child(boat))
}

fn first_jobs() -> [Vec<Job>; 3] {
    let job = |id, name: &str, boat: &str| Job {
        id,
        name: name.into(),
        boat: boat.into(),
    };
    [
        vec![
            job(1, "Mend the sail", "Albatross"),
            job(2, "Paint the hull", "Curlew"),
            job(3, "New ropes", "Dipper"),
        ],
        vec![
            job(4, "Clean the pump", "Barnacle"),
            job(5, "Oil the winch", "Egret"),
        ],
        vec![job(6, "Tar the deck", "Fulmar")],
    ]
}
