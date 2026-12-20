/// Native arm of the `list` scenario: an `NSTableView` that reuses its row views, scrolled by a
/// fixed step on every display-link tick.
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
    static let muted = color(0x94a3b8)
    static let accents = [color(0x22d3ee), color(0x4ade80), color(0xfbbf24), color(0xf472b6)]
}

let notes = [
    "Moves with one offset", "Laid out once, at mount", "Cut by the box it scrolls in",
    "Tapped where it is now",
]
let lateFactor = 1.5
let rowHeight: CGFloat = 64
let rowGap: CGFloat = 8
let padding: CGFloat = 16

func percentile(_ sorted: [Double], _ p: Double) -> Double {
    guard !sorted.isEmpty else { return 0 }
    return sorted[min(sorted.count - 1, Int((Double(sorted.count - 1) * p).rounded()))]
}

func label(_ text: String, size: CGFloat, color: NSColor) -> NSTextField {
    let field = NSTextField(labelWithString: text)
    field.font = NSFont.systemFont(ofSize: size)
    field.textColor = color
    return field
}

final class Flipped: NSView {
    override var isFlipped: Bool { true }
}

/// One row: a rounded panel, a round badge and two lines of text.
final class RowView: NSView {
    static let identifier = NSUserInterfaceItemIdentifier("row")
    let badge = CALayer()
    let title = label("", size: 16, color: Palette.ink)
    let note = label("", size: 13, color: Palette.muted)

    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        identifier = RowView.identifier
        wantsLayer = true
        layer?.backgroundColor = Palette.panel.cgColor
        layer?.cornerRadius = 12
        badge.cornerRadius = 20
        badge.frame = CGRect(x: 12, y: 12, width: 40, height: 40)
        layer?.addSublayer(badge)
        title.frame = NSRect(x: 64, y: 11, width: 300, height: 20)
        note.frame = NSRect(x: 64, y: 33, width: 300, height: 18)
        addSubview(title)
        addSubview(note)
    }

    required init?(coder: NSCoder) { nil }

    func show(_ row: Int) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        badge.backgroundColor = Palette.accents[row % Palette.accents.count].cgColor
        CATransaction.commit()
        title.stringValue = "Row \(row + 1)"
        note.stringValue = notes[row % notes.count]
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
        let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("rows"))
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
window.title = "AppKit: \(options.count) rows"

let root = Flipped(frame: frame)
root.wantsLayer = true
root.layer?.backgroundColor = Palette.background.cgColor
let headerHeight: CGFloat = padding + 28 + 2 + 18 + padding
let title = label("Aratu", size: 22, color: Palette.ink)
title.frame = NSRect(x: padding, y: padding, width: 300, height: 28)
let subtitle = label("\(options.count) rows", size: 14, color: Palette.muted)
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
