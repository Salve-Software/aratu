//! The screens that are counted, each at a small size and at one ten times larger.

use aratu_ui::{
    Align, Board, Element, Headless, Insets, Rgba, Signal, Slot, Spring, column, list, list_of,
    measured_list, row, scroll, show, signal, spring, text, text_area, text_input,
};

use crate::counter::Count;
use crate::system::{Display, SCALE, SIZE, System};

const FRAME: f64 = 1.0 / 120.0;
const HOLD: f64 = 0.6;
const INK: Rgba = Rgba::hex(0x0f_17_2a);
const PALE: Rgba = Rgba::hex(0xe2_e8_f0);
const NOTES: [&str; 4] = [
    "Moves with one offset",
    "Laid out once, as it is mounted",
    "Cut by the box that it scrolls in",
    "Tapped where it is now",
];

type Run = fn(System, usize, &str) -> Option<f64>;

pub(crate) struct Case {
    pub(crate) name: &'static str,
    pub(crate) sizes: [usize; 2],
    pub(crate) run: Run,
}

pub(crate) const fn case(name: &'static str, sizes: [usize; 2], run: Run) -> Case {
    Case { name, sizes, run }
}

pub(crate) const CASES: &[Case] = &[
    case(
        "first frame, a page of cards",
        [20, 200],
        |on, count, name| first_frame(on, name, move || page(count)),
    ),
    case("first frame, a list", [1_000, 10_000], |on, count, name| {
        first_frame(on, name, move || {
            column().fill().child(list(count, 64.0, live_row))
        })
    }),
    case("first frame, a text", [200, 2_000], |on, count, name| {
        first_frame(on, name, move || {
            let paragraph = text(words(count)).font_size(16.0).color(INK);
            scroll().fill().child(paragraph)
        })
    }),
    case("a bar over a short chat", [1, 10], |on, count, name| {
        let bottom = signal(80.0);
        let mut screen = Screen::open(on, move || {
            let message = |at| text(format!("Message {at}")).font_size(16.0).color(INK);
            let bar = move || Insets::bottom(bottom.get());
            let rows = scroll().fill().children((0..count).map(message));
            rows.content_insets(bar).stick_to_end()
        });
        screen.each(name, [4, 40], |screen, step| {
            bottom.set(80.0 + step as f32);
            screen.go_on();
        })
    }),
    case("a list scrolls", [1_000, 10_000], |on, count, name| {
        scrolled(on, name, 12.0, move || list(count, 64.0, live_row))
    }),
    case(
        "measured rows scroll",
        [1_000, 10_000],
        |on, count, name| scrolled(on, name, 12.0, move || measured_list(count, 64.0, live_row)),
    ),
    case("first frame, a grid", [1_000, 10_000], |on, count, name| {
        first_frame(on, name, move || column().fill().child(grid(count)))
    }),
    case("a grid scrolls", [1_000, 10_000], |on, count, name| {
        scrolled(on, name, 12.0, move || grid(count))
    }),
    case(
        "a photo comes to an album",
        [1_000, 10_000],
        |on, count, name| {
            let photos = signal((0..count).collect::<Vec<usize>>());
            let mut screen = Screen::open(on, move || column().fill().child(album(photos)));
            screen.each(name, [4, 20], |screen, step| {
                photos.update(|photos| photos.insert(1, count + step));
                screen.go_on();
            })
        },
    ),
    case(
        "first frame, rows to drag",
        [1_000, 10_000],
        |on, count, name| first_frame(on, name, move || column().fill().child(to_drag(count))),
    ),
    case("rows to drag scroll", [1_000, 10_000], |on, count, name| {
        scrolled(on, name, 12.0, move || to_drag(count))
    }),
    case("a row is dragged", [100, 1_000], |on, count, name| {
        let rows = move || column().fill().child(to_drag(count));
        let mut screen = Screen::open(on, rows);
        screen.press([200.0, 160.0]);
        screen.app.advance(HOLD);
        screen.each(name, [20, 120], |screen, step| {
            let way = (step * 4 % 800) as f32;
            screen.move_finger([200.0, 160.0 + way.min(800.0 - way)]);
        })
    }),
    case("a card crosses a board", [100, 1_000], |on, count, name| {
        let mut screen = Screen::open(on, move || board(count));
        screen.press([60.0, 160.0]);
        screen.app.advance(HOLD);
        screen.each(name, [20, 120], |screen, step| {
            let way = (step * 4 % 480) as f32;
            let aside = way.min(480.0 - way);
            screen.move_finger([60.0 + aside, 160.0 + aside / 2.0]);
        })
    }),
    case("a page of cards scrolls", [20, 200], |on, count, name| {
        scrolled(on, name, 2.0, move || page(count))
    }),
    case(
        "a finger scrolls a list",
        [1_000, 10_000],
        |on, count, name| {
            let list = move || column().fill().child(list(count, 64.0, live_row));
            let mut screen = Screen::open(on, list);
            let drag = |screen: &mut Screen, _| {
                screen.app.drag([200.0, 700.0], [200.0, 300.0], 0.5);
                screen.rest();
            };
            screen.each(name, [1, 4], drag)
        },
    ),
    case("a letter in a field", [10, 100], |on, count, name| {
        let value = signal(String::new());
        let mut screen = Screen::open(on, move || {
            let cards = column().gap(4.0).children((0..count).map(card));
            let field = text_input(value).font_size(16.0).height(40.0);
            column().fill().child(field).child(cards)
        });
        screen.app.tap_at(100.0, 20.0);
        screen.each(name, [5, 60], Screen::type_a_letter)
    }),
    case(
        "a letter in a long text",
        [200, 2_000],
        |on, count, name| {
            let value = signal(words(count));
            let mut screen = Screen::open(on, move || {
                let area = text_area(value).font_size(16.0).color(INK);
                scroll().fill().child(area)
            });
            screen.app.tap_at(100.0, 20.0);
            screen.each(name, [5, 60], Screen::type_a_letter)
        },
    ),
    case("one text changes", [1_000, 10_000], |on, count, name| {
        let value = signal(0);
        let mut screen = Screen::open(on, move || {
            let tide = text(move || format!("Tide {}", value.get())).font_size(16.0);
            column().fill().child(tide).child(boxes(count))
        });
        screen.each(name, [20, 120], |screen, step| {
            value.set(step % 90 + 10);
            screen.go_on();
        })
    }),
    case("one color changes", [1_000, 10_000], |on, count, name| {
        let value = signal(0_u8);
        let mut screen = Screen::open(on, move || {
            let lamp = row().size(50.0, 50.0);
            let lamp = lamp.background(move || Rgba::rgb(value.get(), 9, 9));
            column().fill().child(lamp).child(boxes(count))
        });
        screen.each(name, [20, 120], |screen, step| {
            value.set(step as u8);
            screen.go_on();
        })
    }),
    case(
        "one box pushes the rest",
        [100, 1_000],
        |on, count, name| {
            let height = signal(20.0_f32);
            let mut screen = Screen::open(on, move || {
                let rows = (0..count).map(|_| row().height(12.0).background(INK));
                let first = row().height(move || height.get());
                column().fill().child(first).children(rows)
            });
            screen.each(name, [20, 100], |screen, step| {
                height.set(20.0 + (step % 50) as f32);
                screen.go_on();
            })
        },
    ),
    case("all colors change", [100, 1_000], |on, count, name| {
        let value = signal(0_u8);
        let mut screen = Screen::open(on, move || {
            let color = move || Rgba::rgb(value.get(), 9, 9);
            let boxes = (0..count).map(|_| row().size(20.0, 20.0).radius(4.0).background(color));
            row().wrap().gap(4.0).children(boxes)
        });
        screen.each(name, [20, 60], |screen, step| {
            value.set(step as u8);
            screen.go_on();
        })
    }),
    case("cards on springs", [10, 100], |on, count, name| {
        let places: Vec<Signal<f32>> = (0..count).map(|_| signal(0.0)).collect();
        let shown = places.clone();
        let mut screen = Screen::open(on, move || {
            let cards = shown.into_iter().enumerate();
            let cards = cards.map(|(at, place)| card(at).offset(move || [place.get(), 0.0]));
            column().fill().children(cards)
        });
        screen.each(name, [60, 120], |screen, step| {
            if step % 60 == 0 {
                let to = if step % 120 == 0 { 100.0 } else { 0.0 };
                for place in &places {
                    spring(*place, to, Spring::default());
                }
            }
            screen.go_on();
        })
    }),
    case("a page of cards closes", [20, 200], |on, count, name| {
        let is_open = signal(true);
        let mut screen = Screen::open(on, move || {
            let page = show(move || is_open.get(), move || page(count));
            column().fill().child(page)
        });
        for is_there in [false, true] {
            is_open.set(is_there);
            screen.rest();
        }
        screen.once(name, |screen| {
            is_open.set(false);
            screen.go_on();
        })
    }),
    case("all cards get denser", [20, 200], |on, count, name| {
        let is_dense = signal(false);
        let mut screen = Screen::open(on, move || {
            let padding = move || if is_dense.get() { 8.0 } else { 12.0 };
            let cards = (0..count).map(move |at| card(at).padding(padding));
            scroll().fill().child(column().gap(8.0).children(cards))
        });
        screen.each(name, [4, 10], |screen, step| {
            is_dense.set(step % 2 == 0);
            screen.go_on();
        })
    }),
    case("all cards get narrower", [20, 200], |on, count, name| {
        let width = signal(390.0_f32);
        let mut screen = Screen::open(on, move || {
            let cards = column().gap(8.0).children((0..count).map(card));
            scroll().fill().child(cards.width(move || width.get()))
        });
        screen.each(name, [4, 10], |screen, step| {
            width.set(390.0 - (step % 4) as f32 * 20.0);
            screen.go_on();
        })
    }),
    case("cards come and go", [20, 200], |on, count, name| {
        let shown: Signal<Vec<usize>> = signal((0..count).collect());
        let few = shown.get();
        let half = few.len() / 2;
        let new = (count..count + count / 10).collect::<Vec<usize>>();
        let more = [&few[..half], &new[..], &few[half..]].concat();
        let mut screen = Screen::open(on, move || {
            let cards = column().gap(8.0);
            scroll()
                .fill()
                .child(cards.each_value(move || shown.get(), card))
        });
        screen.each(name, [4, 10], |screen, step| {
            shown.set(if step % 2 == 0 { &more } else { &few }.clone());
            screen.go_on();
        })
    }),
    case("nothing happens", [1_000, 10_000], |on, count, name| {
        let mut screen = Screen::open(on, move || boxes(count));
        screen.each(name, [20, 120], |screen, _| screen.go_on())
    }),
];

pub(crate) struct Screen {
    app: Headless,
    display: Display,
}

impl Screen {
    pub(crate) fn open(on: System, root: impl FnOnce() -> Element + 'static) -> Self {
        let mut screen = Self::opening(on, root);
        screen.rest();
        screen
    }

    // With what comes in still on its way.
    pub(crate) fn opening(on: System, root: impl FnOnce() -> Element + 'static) -> Self {
        let [width, height] = SIZE;
        let mut screen = Self {
            app: Headless::new(width, height, SCALE, root),
            display: on.display(),
        };
        screen.show();
        screen
    }

    fn show(&mut self) {
        self.display.show(&mut self.app);
    }

    fn rest(&mut self) {
        self.app.settle();
        self.show();
    }

    pub(crate) fn go_on(&mut self) {
        self.app.advance(FRAME);
        self.show();
    }

    pub(crate) fn tap(&mut self, [x, y]: [f32; 2]) {
        self.app.tap_at(x, y);
        self.show();
    }

    pub(crate) fn press(&mut self, at: [f32; 2]) {
        self.app.press(at);
        self.show();
    }

    pub(crate) fn move_finger(&mut self, to: [f32; 2]) {
        self.app.move_finger(to, FRAME as f32);
        self.show();
    }

    pub(crate) fn type_a_letter(&mut self, step: usize) {
        self.app.type_text(["a", "b", "o", " "][step % 4]);
        self.show();
    }

    fn once(&mut self, label: &str, frame: impl FnOnce(&mut Self)) -> Option<f64> {
        let mut count = Count::of(&format!("{label}\t1"));
        count.frame(|| frame(self));
        let all = count.end();
        all.map(|all| all as f64)
    }

    // The first frames are left out: they fill what the later ones use again.
    pub(crate) fn each(
        &mut self,
        label: &str,
        [ahead, count]: [usize; 2],
        mut frame: impl FnMut(&mut Self, usize),
    ) -> Option<f64> {
        (0..ahead).for_each(|step| frame(self, step));
        let label = format!("{label}\t{count}");
        let mut counting = Count::of(&label);
        for step in ahead..ahead + count {
            counting.frame(|| frame(self, step));
        }
        counting.end().map(|all| all as f64 / count as f64)
    }
}

pub(crate) fn first_frame(
    on: System,
    label: &str,
    root: impl Fn() -> Element + 'static,
) -> Option<f64> {
    let root = std::rc::Rc::new(root);
    let open = |root: &std::rc::Rc<_>| {
        let root: std::rc::Rc<dyn Fn() -> Element> = std::rc::Rc::<_>::clone(root) as _;
        Screen::opening(on, move || root())
    };
    drop(open(&root));
    let mut opened = None;
    let mut count = Count::of(&format!("{label}\t1"));
    count.frame(|| opened = Some(open(&root)));
    let all = count.end();
    drop(opened);
    all.map(|all| all as f64)
}

fn scrolled(
    on: System,
    label: &str,
    points_a_frame: f64,
    rows: impl FnOnce() -> Element + 'static,
) -> Option<f64> {
    let position = signal(0.0_f64);
    let mut screen = Screen::open(on, move || column().fill().child(rows().position(position)));
    screen.each(label, [60, 160], |screen, step| {
        position.set(step as f64 * points_a_frame);
        screen.go_on();
    })
}

fn grid(count: usize) -> Element {
    list(count, 120.0, |index| tile(move || index.get()))
        .columns(3)
        .gap(4.0)
}

fn album(photos: Signal<Vec<usize>>) -> Element {
    let is_header = move |at: usize| photos.with(|photos| photos[at].is_multiple_of(40));
    let photo = |photo: Signal<usize>| tile(move || photo.get()).height(120.0);
    list_of(photos, |photo| *photo, photo)
        .columns(3)
        .gap(4.0)
        .headers(is_header)
}

fn tile(index: impl Fn() -> usize + Copy + 'static) -> Element {
    let name = text(move || index().to_string()).font_size(11.0);
    let color = move || Rgba::rgb((index() % 200) as u8, 90, 200);
    row().center().radius(4.0).background(color).child(name)
}

fn to_drag(count: usize) -> Element {
    let boats = signal((0..count).collect::<Vec<usize>>());
    let row = |boat: Signal<usize>| live_row(boat);
    list_of(boats, |boat| *boat, row).reorderable(move |from, to| boats.move_item(from, to))
}

fn board(count: usize) -> Element {
    let cards = [0, 1, 2].map(|list| {
        let first = list * count;
        signal((first..first + count).collect::<Vec<usize>>())
    });
    let board = Board::new(move |from: Slot<usize>, to: Slot<usize>| {
        let mut moved = 0;
        cards[from.list].update(|cards| moved = cards.remove(from.index));
        cards[to.list].update(|cards| cards.insert(to.index, moved));
    });
    let lists = [0, 1, 2].map(|list| {
        let row = |card: Signal<usize>| live_row(card);
        let rows = list_of(cards[list], |card| *card, row);
        rows.reorderable_on(board, list).flex(1.0)
    });
    row().fill().align(Align::Stretch).children(lists)
}

fn boxes(count: usize) -> Element {
    let boxes = (0..count).map(|_| row().size(20.0, 20.0).background(PALE));
    row().wrap().gap(4.0).children(boxes)
}

fn page(count: usize) -> Element {
    let cards = column().gap(8.0).padding(16.0);
    scroll().fill().child(cards.children((0..count).map(card)))
}

fn card(index: usize) -> Element {
    let name = text(format!("Boat {index}")).font_size(16.0).bold();
    let note = text(NOTES[index % NOTES.len()]).font_size(13.0);
    let texts = column().gap(4.0).flex(1.0).child(name).child(note);
    let count = text(format!("{}", index * 7)).font_size(11.0);
    let tag = row().center().size(44.0, 20.0).radius(10.0);
    let dot = row().size(40.0, 40.0).radius(20.0);
    row()
        .gap(12.0)
        .padding(12.0)
        .radius(12.0)
        .background(Rgba::WHITE)
        .border(1.0, PALE)
        .child(dot.background(Rgba::hex(0x4a_de_80)))
        .child(texts)
        .child(tag.background(Rgba::hex(0x22_d3_ee)).child(count))
}

fn live_row(index: Signal<usize>) -> Element {
    let name = text(move || format!("Boat {}", index.get())).font_size(16.0);
    let note = move || NOTES[index.get() % NOTES.len()].to_owned();
    let texts = column().gap(4.0).flex(1.0).child(name);
    let texts = texts.child(text(note).font_size(13.0));
    let dot = row().size(40.0, 40.0).radius(20.0);
    let color = move || Rgba::rgb((index.get() % 200) as u8, 90, 200);
    row()
        .height(64.0)
        .gap(12.0)
        .padding(12.0)
        .radius(12.0)
        .background(Rgba::WHITE)
        .child(dot.background(color))
        .child(texts)
}

fn words(count: usize) -> String {
    let words = ["tide ", "harbor ", "boat ", "a ", "lantern "];
    words.into_iter().cycle().take(count).collect()
}
