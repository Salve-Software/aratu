/// Native arm of the `article` scenario: one `NSTextView` with all of the text, or a label per
/// paragraph, scrolled by a fixed step or written in on every display-link tick.
import AppKit
import QuartzCore

struct Options {
    var count = 200
    var frames = 600
    var speed = 12
    var labels = false
    var edit = false

    init(arguments: [String]) {
        var index = 1
        while index < arguments.count {
            let value = index + 1 < arguments.count ? Int(arguments[index + 1]) ?? 0 : 0
            switch arguments[index] {
            case "--count": (count, index) = (value, index + 1)
            case "--frames": (frames, index) = (value, index + 1)
            case "--speed": (speed, index) = (value, index + 1)
            case "--labels": labels = true
            case "--edit": edit = true
            default: break
            }
            index += 1
        }
    }
}

func color(_ hex: Int) -> NSColor {
    NSColor(
        srgbRed: CGFloat((hex >> 16) & 0xff) / 255,
        green: CGFloat((hex >> 8) & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255,
        alpha: 1
    )
}

let ink = color(0x0f172a)
let bodyInk = color(0x1e293b)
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
let written = Array("At noon the mud is warm and nothing moves. ")
let margin: CGFloat = 20
let gap: CGFloat = 16
let section = 8
let lateFactor = 1.5

func paragraph(_ index: Int) -> String {
    let count = 4 + index * 7 % 6
    return (0..<count).map { sentences[(index * 5 + $0 * 3) % sentences.count] }
        .joined(separator: " ")
}

func percentile(_ sorted: [Double], _ p: Double) -> Double {
    guard !sorted.isEmpty else { return 0 }
    return sorted[min(sorted.count - 1, Int((Double(sorted.count - 1) * p).rounded()))]
}

let bodyAttributes: [NSAttributedString.Key: Any] = {
    let style = NSMutableParagraphStyle()
    (style.minimumLineHeight, style.maximumLineHeight) = (26, 26)
    return [.font: NSFont.systemFont(ofSize: 17), .foregroundColor: bodyInk, .paragraphStyle: style]
}()

final class Flipped: NSView {
    override var isFlipped: Bool { true }
}

/// All of the text in one view, laid out by TextKit 2 where it shows.
func wholeText(width: CGFloat) -> NSTextView {
    let view = NSTextView(usingTextLayoutManager: true)
    view.frame = NSRect(x: 0, y: 0, width: width, height: 0)
    view.isEditable = options.edit
    view.isVerticallyResizable = true
    view.isHorizontallyResizable = false
    view.autoresizingMask = [.width]
    view.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: .greatestFiniteMagnitude)
    view.textContainerInset = NSSize(width: margin, height: margin)
    view.textContainer?.lineFragmentPadding = 0
    view.textContainer?.widthTracksTextView = true
    view.backgroundColor = .white
    view.typingAttributes = bodyAttributes
    let text = (0..<options.count).map(paragraph).joined(separator: "\n\n")
    view.textStorage?.setAttributedString(NSAttributedString(string: text, attributes: bodyAttributes))
    return view
}

/// A label for each title and each paragraph, one under the other.
func labels(width: CGFloat) -> NSView {
    let page = Flipped()
    var top = margin
    func add(_ label: NSTextField) {
        let room = NSRect(x: 0, y: 0, width: width - 2 * margin, height: .greatestFiniteMagnitude)
        let height = label.cell?.cellSize(forBounds: room).height ?? 0
        label.frame = NSRect(x: margin, y: top, width: room.width, height: height)
        page.addSubview(label)
        top += height + gap
    }
    for index in 0..<options.count {
        if index % section == 0 {
            let title = NSTextField(labelWithString: "\(index / section + 1). The tide")
            title.font = .systemFont(ofSize: 24, weight: .bold)
            title.textColor = ink
            add(title)
        }
        let text = NSAttributedString(string: paragraph(index), attributes: bodyAttributes)
        let label = NSTextField(labelWithAttributedString: text)
        label.maximumNumberOfLines = 0
        label.cell?.wraps = true
        add(label)
    }
    page.frame = NSRect(x: 0, y: 0, width: width, height: top - gap + margin)
    return page
}

final class Controller: NSObject {
    let scroll = NSScrollView()
    var link: CADisplayLink?
    var position: CGFloat = 0
    var step = CGFloat(options.speed)
    var starts: [Double] = []
    var work: [Double] = []
    var frameStart: Double?

    func start(in view: NSView) {
        let link = view.displayLink(target: self, selector: #selector(tick(_:)))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        self.link = link

        let observer = CFRunLoopObserverCreateWithHandler(
            kCFAllocatorDefault, CFRunLoopActivity.beforeWaiting.rawValue, true, CFIndex.max
        ) { [unowned self] _, _ in self.frameCommitted() }
        CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
    }

    @objc func tick(_ link: CADisplayLink) {
        let now = CACurrentMediaTime()
        starts.append(now)
        frameStart = now
        if options.edit, let view = scroll.documentView as? NSTextView {
            let next = String(written[work.count % written.count])
            view.insertText(next, replacementRange: NSRange(location: work.count, length: 0))
            return
        }
        let clip = scroll.contentView
        let end = max(0, (scroll.documentView?.frame.height ?? 0) - clip.bounds.height)
        let next = min(max(position + step, 0), end)
        if next == position { step = -step }
        position = next
        clip.scroll(to: NSPoint(x: 0, y: position))
        scroll.reflectScrolledClipView(clip)
    }

    func frameCommitted() {
        guard let start = frameStart else { return }
        frameStart = nil
        work.append((CACurrentMediaTime() - start) * 1e6)
        if work.count == 1 {
            print("first-frame")
            fflush(stdout)
        }
        if work.count >= options.frames { finish() }
    }

    func finish() {
        var intervals: [Double] = []
        for index in 1..<starts.count { intervals.append((starts[index] - starts[index - 1]) * 1e6) }
        let sortedIntervals = intervals.sorted()
        let steady = Array(work.dropFirst()).sorted()
        let median = percentile(sortedIntervals, 0.50)
        let late = intervals.filter { $0 > median * lateFactor }.count
        let wall = (starts.last! - starts.first!) * 1e3
        let fps = wall > 0 ? Double(starts.count - 1) / (wall / 1e3) : 0
        print(
            String(
                format:
                    "{\"frames\":%d,\"wall_ms\":%.1f,\"fps\":%.2f,\"first_work_us\":%.1f,"
                    + "\"work_p50_us\":%.1f,\"work_p95_us\":%.1f,\"work_p99_us\":%.1f,\"work_max_us\":%.1f,"
                    + "\"interval_p50_us\":%.1f,\"interval_p95_us\":%.1f,\"interval_p99_us\":%.1f,"
                    + "\"interval_max_us\":%.1f,\"late_frames\":%d}",
                work.count, wall, fps, work.first ?? 0,
                percentile(steady, 0.50), percentile(steady, 0.95), percentile(steady, 0.99), steady.last ?? 0,
                median, percentile(sortedIntervals, 0.95), percentile(sortedIntervals, 0.99),
                sortedIntervals.last ?? 0, late
            )
        )
        fflush(stdout)
        exit(0)
    }
}

let options = Options(arguments: CommandLine.arguments)
let app = NSApplication.shared
app.setActivationPolicy(.regular)

let frame = NSRect(x: 0, y: 0, width: 432, height: 900)
let window = NSWindow(
    contentRect: frame, styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false
)
window.title = "AppKit: \(options.count) paragraphs"

let controller = Controller()
controller.scroll.frame = frame
controller.scroll.drawsBackground = true
controller.scroll.backgroundColor = .white
controller.scroll.hasVerticalScroller = false
controller.scroll.documentView = options.labels ? labels(width: frame.width) : wholeText(width: frame.width)
window.contentView = controller.scroll
window.center()
window.makeKeyAndOrderFront(nil)
if let text = controller.scroll.documentView as? NSTextView, options.edit {
    window.makeFirstResponder(text)
}
app.activate(ignoringOtherApps: true)
controller.start(in: controller.scroll)
app.run()
