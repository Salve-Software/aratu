/// Native arm of the `feed` scenario: an `NSTableView` that reuses its row views, each with an
/// avatar layer and three labels, scrolled by a fixed step on every display-link tick.
import AppKit
import QuartzCore

struct Options {
    var count = 10_000
    var frames = 600
    var speed = 12

    init(arguments: [String]) {
        var index = 1
        while index + 1 < arguments.count {
            let value = Int(arguments[index + 1]) ?? 0
            switch arguments[index] {
            case "--count": count = value
            case "--frames": frames = value
            case "--speed": speed = value
            default: break
            }
            index += 2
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

enum Palette {
    static let background = color(0x0f172a)
    static let panel = color(0x1e293b)
    static let ink = color(0xe2e8f0)
    static let body = color(0xcbd5e1)
    static let muted = color(0x94a3b8)
}

let names = [
    "Ana Ribeiro", "Bruno Costa", "Carla Mendes", "Diego Alves", "Elisa Nunes", "Felipe Souza",
    "Gabriela Lima", "Heitor Rocha", "Isabela Martins", "João Pereira", "Larissa Gomes",
    "Mateus Carvalho",
]
let times = ["now", "2m", "15m", "1h", "3h", "yesterday"]
let posts = [
    "Shipped the new onboarding flow today.",
    "Does anyone have a good recipe for moqueca? Asking for a dinner on Saturday with a few friends who have never had it.",
    "Running club meets at 6 tomorrow by the lake, bring water.",
    "The crab scuttled sideways across the mangrove roots faster than I could follow it with the camera, so this is the only photo I have of it.",
    "Coffee first.",
    "Reading about retained scenes and dirty pages, and how a frame can cost what changed instead of what is on the screen.",
    "Three hours of rain and the street is a river again.",
    "Finally beat the last level after a week of trying. My thumbs hurt and I regret nothing at all.",
    "Who else is going to the meetup on Thursday?",
    "Long post incoming: we moved the whole build to a single workspace, cut the dependency tree by a third, and the cold build went from four minutes to under two on the same laptop.",
]
let avatarFolder = URL(fileURLWithPath: CommandLine.arguments[0])
    .deletingLastPathComponent()
    .appendingPathComponent("../assets/avatars")
let avatars: [NSImage] = (0..<16).map { index in
    let path = avatarFolder.appendingPathComponent(String(format: "%02d.png", index)).path
    return NSImage(contentsOfFile: path) ?? NSImage(size: NSSize(width: 1, height: 1))
}
let lateFactor = 1.5
let rowHeight: CGFloat = 96
let avatarSize: CGFloat = 44
let rowGap: CGFloat = 8
let padding: CGFloat = 16

func percentile(_ sorted: [Double], _ p: Double) -> Double {
    guard !sorted.isEmpty else { return 0 }
    return sorted[min(sorted.count - 1, Int((Double(sorted.count - 1) * p).rounded()))]
}

func label(_ text: String, size: CGFloat, color: NSColor, weight: NSFont.Weight = .regular)
    -> NSTextField
{
    let field = NSTextField(labelWithString: text)
    field.font = NSFont.systemFont(ofSize: size, weight: weight)
    field.textColor = color
    return field
}

final class Flipped: NSView {
    override var isFlipped: Bool { true }
}

/// One post: a rounded panel, a round avatar, a bold name with a time beside it and up to
/// two lines of text that end in an ellipsis.
final class RowView: NSView {
    static let identifier = NSUserInterfaceItemIdentifier("post")
    let avatar = CALayer()
    let name = label("", size: 15, color: Palette.ink, weight: .bold)
    let time = label("", size: 13, color: Palette.muted)
    let post = NSTextField(wrappingLabelWithString: "")

    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        identifier = RowView.identifier
        wantsLayer = true
        layer?.backgroundColor = Palette.panel.cgColor
        layer?.cornerRadius = 12
        avatar.frame = CGRect(x: 12, y: 12, width: avatarSize, height: avatarSize)
        avatar.cornerRadius = avatarSize / 2
        avatar.masksToBounds = true
        avatar.contentsGravity = .resizeAspectFill
        layer?.addSublayer(avatar)
        post.font = NSFont.systemFont(ofSize: 15)
        post.textColor = Palette.body
        post.maximumNumberOfLines = 2
        post.cell?.wraps = true
        post.cell?.truncatesLastVisibleLine = true
        addSubview(name)
        addSubview(time)
        addSubview(post)
    }

    required init?(coder: NSCoder) { nil }

    override func layout() {
        super.layout()
        let left: CGFloat = 12 + avatarSize + 12
        let width = max(0, bounds.width - left - 12)
        name.sizeToFit()
        name.frame.origin = NSPoint(x: left, y: 12)
        time.sizeToFit()
        time.frame.origin = NSPoint(x: name.frame.maxX + 8, y: 14)
        post.frame = NSRect(x: left, y: 36, width: width, height: 40)
    }

    func show(_ row: Int) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        avatar.contents = avatars[row % avatars.count]
        CATransaction.commit()
        name.stringValue = names[row % names.count]
        time.stringValue = times[row % times.count]
        post.stringValue = posts[row % posts.count]
        needsLayout = true
    }
}

final class ListController: NSObject, NSTableViewDataSource, NSTableViewDelegate {
    let options: Options
    let scroll = NSScrollView()
    let table = NSTableView()
    var link: CADisplayLink?
    var position: CGFloat = 0
    var step: CGFloat
    var starts: [Double] = []
    var work: [Double] = []
    var frameStart: Double?

    init(options: Options) {
        self.options = options
        step = CGFloat(options.speed)
        super.init()
        let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("posts"))
        column.resizingMask = .autoresizingMask
        table.addTableColumn(column)
        table.headerView = nil
        table.rowHeight = rowHeight
        table.intercellSpacing = NSSize(width: 0, height: rowGap)
        table.backgroundColor = Palette.background
        table.selectionHighlightStyle = .none
        table.style = .plain
        table.usesAutomaticRowHeights = false
        table.dataSource = self
        table.delegate = self
        scroll.documentView = table
        scroll.drawsBackground = true
        scroll.backgroundColor = Palette.background
        scroll.hasVerticalScroller = false
        scroll.contentInsets = NSEdgeInsets(top: 0, left: padding, bottom: padding, right: padding)
        scroll.automaticallyAdjustsContentInsets = false
    }

    func numberOfRows(in tableView: NSTableView) -> Int { options.count }

    func tableView(_ tableView: NSTableView, viewFor column: NSTableColumn?, row: Int) -> NSView? {
        let view =
            tableView.makeView(withIdentifier: RowView.identifier, owner: nil) as? RowView
            ?? RowView(frame: .zero)
        view.show(row)
        return view
    }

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

        let clip = scroll.contentView
        let end = max(0, table.frame.height + padding - clip.bounds.height)
        let next = min(max(position + step, 0), end)
        if next == position { step = -step }
        position = next
        clip.scroll(to: NSPoint(x: clip.bounds.origin.x, y: position))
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
window.title = "AppKit: \(options.count) posts"

let root = Flipped(frame: frame)
root.wantsLayer = true
root.layer?.backgroundColor = Palette.background.cgColor
let headerHeight: CGFloat = padding + 28 + 2 + 18 + padding
let title = label("Aratu", size: 22, color: Palette.ink, weight: .bold)
title.frame = NSRect(x: padding, y: padding, width: 300, height: 28)
let subtitle = label("\(options.count) posts", size: 14, color: Palette.muted)
subtitle.frame = NSRect(x: padding, y: padding + 30, width: 300, height: 18)
root.addSubview(title)
root.addSubview(subtitle)

let controller = ListController(options: options)
controller.scroll.frame = NSRect(
    x: 0, y: headerHeight, width: frame.width, height: frame.height - headerHeight
)
controller.scroll.autoresizingMask = [.width, .height]
root.addSubview(controller.scroll)

window.contentView = root
window.center()
window.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)
controller.start(in: root)
app.run()
