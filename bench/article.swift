/// The text of `examples/article`, for the native arms.
let sentences = [
    "The aratu is a small red crab that lives among the roots of the mangrove.",
    "It climbs.",
    "When the tide comes in it goes up the trunks, and when the tide leaves it comes down to eat.",
    "Nobody who has tried to catch one by hand has much good to say about their own reflexes.",
    "The roots hold the mud in place, and the mud holds everything else.",
    "At low water the channel is narrow enough to cross on foot, if you know where the holes are.",
    "Leaves fall all year, and the crabs take most of them before the water does.",
    "What they do not eat they bury, which is how the ground here came to be what it is.",
    "A single tree can feed a few hundred of them.",
    "Seen from the boat, the bank seems to move by itself.",
    "The fishermen say the noise stops a moment before rain; I have not been able to confirm it.",
    "They go sideways, of course, but on a trunk sideways is as good a way up as any.",
    "By evening the light comes in under the canopy and every wet root turns the same color.",
    "Then the tide turns, and it all begins again.",
]
let section = 8

/// A paragraph of four to nine sentences, always the same for its number.
func paragraph(_ index: Int) -> String {
    let count = 4 + index * 7 % 6
    return (0..<count).map { sentences[(index * 5 + $0 * 3) % sentences.count] }
        .joined(separator: " ")
}
