/// Measures edits to fully mounted rows with views or Core Animation layers.
import AppKit
import QuartzCore

struct Options {
    var rows = 1_000
    var rounds = 5

    init(arguments: [String]) {
        var index = 1
        while index < arguments.count {
            guard index + 1 < arguments.count, let value = Int(arguments[index + 1]), value > 0
            else { exit(2) }
            switch arguments[index] {
            case "--rows": rows = value
            case "--rounds": rounds = value
            default: exit(2)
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

let background = color(0x0f172a)
let ink = color(0xe2e8f0)
let muted = color(0x94a3b8)
let steps = ["create", "update", "swap", "remove", "append", "replace", "clear"]
let rest = 12
let rowHeight: CGFloat = 28

final class Flipped: NSView {
    override var isFlipped: Bool { true }
}

#if LAYERS
let scale = NSScreen.main?.backingScaleFactor ?? 2

func label(_ text: String, color: NSColor, frame: CGRect) -> CATextLayer {
    let layer = CATextLayer()
    layer.string = text
    layer.font = NSFont.systemFont(ofSize: 14)
    layer.fontSize = 14
    layer.foregroundColor = color.cgColor
    layer.contentsScale = scale
    layer.frame = frame
    return layer
}

final class Row {
    let layer = CALayer()
    let text: CATextLayer

    init(id: Int, width: CGFloat) {
        layer.anchorPoint = .zero
        layer.bounds = CGRect(x: 0, y: 0, width: width, height: rowHeight)
        text = label(
            "row number \(id)", color: ink, frame: CGRect(x: 72, y: 4, width: width - 76, height: 20)
        )
        layer.addSublayer(
            label("\(id)", color: muted, frame: CGRect(x: 4, y: 4, width: 60, height: 20))
        )
        layer.addSublayer(text)
    }

    func attach(to document: NSView) { document.layer?.addSublayer(layer) }
    func detach() { layer.removeFromSuperlayer() }
    func move(to y: CGFloat) { layer.position = CGPoint(x: 0, y: y) }
    func update() { text.string = ((text.string as? String) ?? "") + " !" }
}
#else
func label(_ text: String, color: NSColor) -> NSTextField {
    let field = NSTextField(labelWithString: text)
    field.font = NSFont.systemFont(ofSize: 14)
    field.textColor = color
    return field
}

final class Row: NSView {
    let number: NSTextField
    let text: NSTextField

    override var isFlipped: Bool { true }

    init(id: Int, width: CGFloat) {
        number = label("\(id)", color: muted)
        text = label("row number \(id)", color: ink)
        super.init(frame: NSRect(x: 0, y: 0, width: width, height: rowHeight))
        number.frame = NSRect(x: 4, y: 4, width: 60, height: 20)
        text.frame = NSRect(x: 72, y: 4, width: width - 76, height: 20)
        addSubview(number)
        addSubview(text)
    }

    required init?(coder: NSCoder) { nil }

    func attach(to document: NSView) { document.addSubview(self) }
    func detach() { removeFromSuperview() }
    func move(to y: CGFloat) { setFrameOrigin(NSPoint(x: 0, y: y)) }
    func update() { text.stringValue += " !" }
}
#endif

final class Rows: NSObject {
    let options: Options
    let scroll = NSScrollView()
    let document = Flipped()
    var rows: [Row] = []
    var nextId = 0
    var frame = 0
    /// The operation whose cost is still being paid, and when it began.
    var pending: (step: Int, start: Double)?
    var spent: [[Double]] = Array(repeating: [], count: steps.count)
    var link: CADisplayLink?

    init(options: Options) {
        self.options = options
        super.init()
        document.wantsLayer = true
        scroll.documentView = document
        scroll.drawsBackground = true
        scroll.backgroundColor = background
        scroll.hasVerticalScroller = false
    }

    func make(_ count: Int) -> [Row] {
        let width = scroll.contentSize.width
        let made = (nextId..<nextId + count).map { Row(id: $0, width: width) }
        nextId += count
        return made
    }

    /// Puts every row from `first` on at its place and sizes the document to hold them all.
    func place(from first: Int) {
        for index in first..<rows.count {
            rows[index].move(to: CGFloat(index) * rowHeight)
        }
        document.setFrameSize(
            NSSize(width: scroll.contentSize.width, height: CGFloat(rows.count) * rowHeight)
        )
    }

    func add(_ made: [Row]) {
        let first = rows.count
        rows.append(contentsOf: made)
        for row in made { row.attach(to: document) }
        place(from: first)
    }

    func clear() {
        for row in rows { row.detach() }
        rows.removeAll()
        place(from: 0)
    }

    func apply(_ step: Int) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        switch steps[step] {
        case "create":
            add(make(options.rows))
        case "replace":
            clear()
            add(make(options.rows))
        case "update":
            for index in stride(from: 0, to: rows.count, by: 10) {
                rows[index].update()
            }
        case "swap":
            let last = rows.count - 2
            if last > 1 {
                rows.swapAt(1, last)
                rows[1].move(to: rowHeight)
                rows[last].move(to: CGFloat(last) * rowHeight)
            }
        case "remove":
            if !rows.isEmpty {
                let index = rows.count / 2
                rows.remove(at: index).detach()
                place(from: index)
            }
        case "append":
            add(make(options.rows))
        default:
            clear()
        }
    }

    func start(in view: NSView) {
        let link = view.displayLink(target: self, selector: #selector(tick(_:)))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        self.link = link

        let observer = CFRunLoopObserverCreateWithHandler(
            kCFAllocatorDefault, CFRunLoopActivity.beforeWaiting.rawValue, true, CFIndex.max
        ) { [unowned self] _, _ in self.settled() }
        CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
    }

    func settled() {
        guard let (step, start) = pending else { return }
        pending = nil
        spent[step].append((CACurrentMediaTime() - start) * 1e6)
    }

    @objc func tick(_ link: CADisplayLink) {
        guard pending == nil else { return }
        guard frame >= rest else {
            frame += 1
            return
        }
        let step = (frame / rest - 1) % steps.count
        if frame % rest == 1 {
            pending = (step, CACurrentMediaTime())
            apply(step)
        }
        frame += 1
        if frame >= options.rounds * steps.count * rest + rest { finish() }
    }

    func finish() {
        precondition(spent.allSatisfy { $0.count == options.rounds })
        let fields = zip(steps, spent).map { step, times -> String in
            let sorted = times.sorted()
            let median = sorted[sorted.count / 2]
            return String(format: "\"%@_us\":%.1f", step, median)
        }
        print("{\"rows\":\(options.rows),\"rounds\":\(options.rounds),\(fields.joined(separator: ","))}")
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
window.title = "AppKit: \(options.rows) rows at a time"

let controller = Rows(options: options)
controller.scroll.frame = frame
controller.scroll.autoresizingMask = [.width, .height]
window.contentView = controller.scroll
window.center()
window.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)
controller.start(in: controller.scroll)
app.run()
