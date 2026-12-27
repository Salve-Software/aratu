//! A grid of cards that animate when they are shuffled, sorted, added and removed.

#[cfg(test)]
mod tests;

use std::time::Duration;

use aratu::{
    Config, Element, Error, Insets, Rgba, Role, Signal, Spring, Transition, batch, column, row,
    safe_area, scroll, signal, text,
};
use support::{Arguments, script};

const USAGE: &str = "\
  --count N        cards to start with (default 60)";

const BACKGROUND: Rgba = Rgba::WHITE;
const BAR_COLOR: Rgba = Rgba::hex(0xf8fafc);
const LINE_COLOR: Rgba = Rgba::hex(0xe2e8f0);
const TEXT_COLOR: Rgba = Rgba::hex(0x0f172a);
const MUTED_COLOR: Rgba = Rgba::hex(0x64748b);
const ACCENT: Rgba = Rgba::hex(0x2563eb);
const CARD_COLORS: [Rgba; 6] = [
    Rgba::hex(0xdc2626),
    Rgba::hex(0xd97706),
    Rgba::hex(0x059669),
    Rgba::hex(0x0891b2),
    Rgba::hex(0x7c3aed),
    Rgba::hex(0xdb2777),
];

const CARD_SIZE: f32 = 66.0;
const SCRIPT_INTERVAL: Duration = Duration::from_millis(800);
const SCRIPT_CARDS: u32 = 4;

/// Runs the example with the options of a command line.
pub fn run(mut arguments: Arguments) -> Result<(), Error> {
    let count = arguments.option("--count").unwrap_or(60);
    let options = arguments.finish(USAGE);
    let is_scripted = options.auto;
    let config = Config {
        title: format!("Aratu: {count} cards"),
        size: (432.0, 900.0),
        background: BACKGROUND,
        ..Config::default()
    };
    options.run(config, move || {
        let deck = Deck::new(count);
        if is_scripted {
            script::every(SCRIPT_INTERVAL, move |step| match step % 4 {
                0 => deck.shuffle(),
                1 => deck.remove_random(SCRIPT_CARDS),
                2 => deck.insert(SCRIPT_CARDS),
                _ => deck.sort(),
            });
        }
        screen(deck)
    })
}

#[derive(Clone, Copy)]
struct Deck {
    cards: Signal<Vec<u32>>,
    next_card: Signal<u32>,
    seed: Signal<u32>,
}

impl Deck {
    fn new(count: u32) -> Self {
        Self {
            cards: signal((1..=count).collect()),
            next_card: signal(count + 1),
            seed: signal(7),
        }
    }

    fn random_below(self, limit: usize) -> usize {
        let seed = self.seed.get_untracked();
        let seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        self.seed.set(seed);
        (seed >> 16) as usize % limit.max(1)
    }

    fn shuffle(self) {
        let mut cards = self.cards.get_untracked();
        for index in (1..cards.len()).rev() {
            cards.swap(index, self.random_below(index + 1));
        }
        self.cards.set(cards);
    }

    fn sort(self) {
        self.cards.update(|cards| cards.sort_unstable());
    }

    fn insert(self, count: u32) {
        let mut cards = self.cards.get_untracked();
        for _ in 0..count {
            let card = self.next_card.get_untracked();
            self.next_card.set(card + 1);
            cards.insert(self.random_below(cards.len() + 1), card);
        }
        self.cards.set(cards);
    }

    fn remove(self, card: u32) {
        self.cards
            .update(|cards| cards.retain(|other| *other != card));
    }

    fn remove_random(self, count: u32) {
        batch(|| {
            for _ in 0..count {
                let cards = self.cards.get_untracked();
                if let Some(card) = cards.get(self.random_below(cards.len())) {
                    self.remove(*card);
                }
            }
        });
    }
}

fn button(label: &str, on_tap: impl Fn() + 'static) -> Element {
    let is_pressed = signal(false);
    row()
        .padding(8.0)
        .on_press(move |pressed| is_pressed.set(pressed))
        .on_tap(on_tap)
        .opacity(move || if is_pressed.get() { 0.4 } else { 1.0 })
        .child(text(label).font_size(17.0).color(ACCENT))
}

fn card(deck: Deck, number: u32) -> Element {
    let is_pressed = signal(false);
    let label = text(number).font_size(22.0).bold().color(Rgba::WHITE);
    column()
        .size(CARD_SIZE, CARD_SIZE)
        .shrink(0.0)
        .radius(14.0)
        .background(CARD_COLORS[number as usize % CARD_COLORS.len()])
        .center()
        .scale(move || if is_pressed.get() { 0.94 } else { 1.0 })
        .on_press(move |pressed| is_pressed.set(pressed))
        .on_tap(move || deck.remove(number))
        .animate_layout(Spring::new(2.5, 0.8))
        .transition(Transition::fade().scale(0.4))
        .child(label)
}

fn toolbar(deck: Deck) -> Element {
    let title = text("Cards")
        .font_size(24.0)
        .bold()
        .color(TEXT_COLOR)
        .accessibility_role(Role::Header);
    let count = text(move || format!("{} on the table", deck.cards.with(Vec::len)))
        .font_size(13.0)
        .color(MUTED_COLOR);
    row()
        .wrap()
        .background(BAR_COLOR)
        .center()
        .gap(4.0)
        .padding_edges(|| safe_area() + Insets::all(8.0) + Insets::left(8.0))
        .child(column().grow(1.0).child(title).child(count))
        .child(button("Shuffle", move || deck.shuffle()))
        .child(button("Sort", move || deck.sort()))
        .child(button("Add", move || deck.insert(1)))
}

fn grid(deck: Deck) -> Element {
    let cards = row()
        .wrap()
        .gap(10.0)
        .each_value(move || deck.cards.get(), move |number| card(deck, number));
    scroll()
        .grow(1.0)
        .shrink(1.0)
        .padding_edges(|| {
            let covered = Insets {
                top: 0.0,
                ..safe_area()
            };
            covered + Insets::all(16.0)
        })
        .child(cards)
}

fn screen(deck: Deck) -> Element {
    column()
        .fill()
        .background(BACKGROUND)
        .child(toolbar(deck))
        .child(row().height(1.0).shrink(0.0).background(LINE_COLOR))
        .child(grid(deck))
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
