//! The messages of the inbox, made up from their index.

const NAMES: [&str; 12] = [
    "Ana Ribeiro",
    "Bruno Costa",
    "Carla Mendes",
    "Diego Alves",
    "Elisa Nunes",
    "Felipe Souza",
    "Gabriela Lima",
    "Heitor Rocha",
    "Isabela Martins",
    "João Pereira",
    "Larissa Gomes",
    "Mateus Carvalho",
];

const SUBJECTS: [&str; 8] = [
    "Tide table for the weekend",
    "Photos from the mangrove 🦀",
    "Your order is on its way",
    "Notes from Tuesday",
    "Can we move the review?",
    "Boat maintenance, second estimate",
    "Dinner on Saturday",
    "Invoice 2047",
];

const PARAGRAPHS: [&str; 6] = [
    "Low tide is at 6:12 on Saturday, which leaves us about three hours to walk to the far bank and back before the channel fills.",
    "I put the photos in the shared folder. The one with the crab halfway up the root is the best of the set, and nobody has noticed the second one behind it yet.",
    "We agreed on two things: the parts are ordered this week, and the engine stays out of the water until someone who is not me has looked at it.",
    "Thursday is full on my side. Friday before noon works, or any time on Monday if the others can make it.",
    "Bring water, a hat and shoes you do not mind losing. The mud on the last stretch takes one every year.",
    "Let me know if anything here looks wrong, and I will fix it before it goes out.",
];

const TIMES: [&str; 6] = ["9:41", "8:15", "Yesterday", "Sunday", "Friday", "Dec 12"];

pub(crate) fn sender(index: usize) -> &'static str {
    NAMES[index * 5 % NAMES.len()]
}

pub(crate) fn initials(index: usize) -> String {
    let words = sender(index).split(' ');
    words.filter_map(|word| word.chars().next()).collect()
}

pub(crate) fn subject(index: usize) -> &'static str {
    SUBJECTS[index * 3 % SUBJECTS.len()]
}

pub(crate) fn time(index: usize) -> &'static str {
    TIMES[(index / 4).min(TIMES.len() - 1)]
}

pub(crate) fn preview(index: usize) -> &'static str {
    PARAGRAPHS[index % PARAGRAPHS.len()]
}

pub(crate) fn body(index: usize) -> impl Iterator<Item = &'static str> {
    (0..4 + index % 3).map(move |at| PARAGRAPHS[(index + at) % PARAGRAPHS.len()])
}
