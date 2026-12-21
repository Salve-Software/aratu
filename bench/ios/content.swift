/// The messages of `examples/mail`, made up from their index, for the native arms.
import UIKit

func color(_ hex: Int) -> UIColor {
    UIColor(
        red: CGFloat((hex >> 16) & 0xff) / 255,
        green: CGFloat((hex >> 8) & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255,
        alpha: 1
    )
}

enum Palette {
    static let bar = color(0xf8fafc)
    static let line = color(0xe2e8f0)
    static let ink = color(0x0f172a)
    static let body = color(0x334155)
    static let muted = color(0x64748b)
    static let accent = color(0x2563eb)
    static let faces = [0xdc2626, 0xd97706, 0x059669, 0x0891b2, 0x7c3aed, 0xdb2777].map(color)
}

enum Message {
    static let count = 1_000

    private static let names = [
        "Ana Ribeiro", "Bruno Costa", "Carla Mendes", "Diego Alves", "Elisa Nunes", "Felipe Souza",
        "Gabriela Lima", "Heitor Rocha", "Isabela Martins", "João Pereira", "Larissa Gomes",
        "Mateus Carvalho",
    ]
    private static let subjects = [
        "Tide table for the weekend", "Photos from the mangrove 🦀", "Your order is on its way",
        "Notes from Tuesday", "Can we move the review?", "Boat maintenance, second estimate",
        "Dinner on Saturday", "Invoice 2047",
    ]
    private static let paragraphs = [
        "Low tide is at 6:12 on Saturday, which leaves us about three hours to walk to the far bank and back before the channel fills.",
        "I put the photos in the shared folder. The one with the crab halfway up the root is the best of the set, and nobody has noticed the second one behind it yet.",
        "We agreed on two things: the parts are ordered this week, and the engine stays out of the water until someone who is not me has looked at it.",
        "Thursday is full on my side. Friday before noon works, or any time on Monday if the others can make it.",
        "Bring water, a hat and shoes you do not mind losing. The mud on the last stretch takes one every year.",
        "Let me know if anything here looks wrong, and I will fix it before it goes out.",
    ]
    private static let times = ["9:41", "8:15", "Yesterday", "Sunday", "Friday", "Dec 12"]

    static func sender(_ index: Int) -> String { names[index * 5 % names.count] }
    static func subject(_ index: Int) -> String { subjects[index * 3 % subjects.count] }
    static func time(_ index: Int) -> String { times[min(index / 4, times.count - 1)] }
    static func preview(_ index: Int) -> String { paragraphs[index % paragraphs.count] }
    static func face(_ index: Int) -> UIColor { Palette.faces[index % Palette.faces.count] }

    static func initials(_ index: Int) -> String {
        String(sender(index).split(separator: " ").compactMap(\.first))
    }

    static func body(_ index: Int) -> [String] {
        (0..<4 + index % 3).map { paragraphs[(index + $0) % paragraphs.count] }
    }
}

/// Says on the standard output that the first frame was committed.
func announceFirstFrame() {
    CATransaction.setCompletionBlock {
        print("first-frame")
        fflush(stdout)
    }
}

/// The number after an option on the command line.
func option(_ name: String) -> Double? {
    let words = CommandLine.arguments
    guard let at = words.firstIndex(of: name), at + 1 < words.count else { return nil }
    return Double(words[at + 1])
}

/// Throws a scroll view down and back up, every four seconds, moving it on each refresh along the
/// curve of `UIScrollView.DecelerationRate.normal`, as its own deceleration does.
final class Thrower: NSObject {
    private let speed: Double
    private let view: UIScrollView
    private var link: CADisplayLink?
    private var began = 0.0
    private var from = 0.0
    private var forward = false

    init(_ view: UIScrollView, speed: Double) {
        self.view = view
        self.speed = speed
        super.init()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { self.start() }
    }

    private func start() {
        forward.toggle()
        (began, from) = (CACurrentMediaTime(), view.contentOffset.y)
        link = CADisplayLink(target: self, selector: #selector(tick))
        link?.add(to: .main, forMode: .common)
        DispatchQueue.main.asyncAfter(deadline: .now() + 4) { self.start() }
    }

    @objc private func tick(_ link: CADisplayLink) {
        let kept = exp(-2.002 * (link.targetTimestamp - began))
        let moved = speed * (1 - kept) / 2.002 * (forward ? 1 : -1)
        view.contentOffset.y = max(0, from + moved)
        if speed * kept < 10 { link.invalidate() }
    }
}
