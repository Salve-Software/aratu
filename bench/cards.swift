/// The cards of `examples/cards` for the native arms, dealt in the same order.
import Foundation

/// How long from one thing done to the cards to the next, and how many come and go at a time.
let pace = 0.8
let hand = 4

struct Table {
    private(set) var cards: [Int]
    private var next: Int
    private var chance: UInt32 = 7
    private var turn = 0

    init(_ count: Int) {
        cards = Array(1...count)
        next = count + 1
    }

    private mutating func below(_ limit: Int) -> Int {
        chance = chance &* 1_103_515_245 &+ 12_345
        return Int(chance >> 16) % max(limit, 1)
    }

    /// Shuffles, takes some cards, brings others and sorts them, one of these at a time.
    mutating func deal() {
        switch turn % 4 {
        case 0:
            for at in stride(from: cards.count - 1, to: 0, by: -1) { cards.swapAt(at, below(at + 1)) }
        case 1:
            for _ in 0..<hand { cards.remove(at: below(cards.count)) }
        case 2:
            for _ in 0..<hand {
                cards.insert(next, at: below(cards.count + 1))
                next += 1
            }
        default:
            cards.sort()
        }
        turn += 1
    }
}
