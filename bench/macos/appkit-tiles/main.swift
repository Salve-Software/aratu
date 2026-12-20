/// Native arm of the `tiles` scenario: one CALayer per tile and CATextLayer for the labels;
/// `--spin` turns and pulses every tile each frame instead of flipping some.
import AppKit
import QuartzCore

struct Options {
    var count = 180
    var frames = 600
    var churn = 8
    var spin = false

    init(arguments: [String]) {
        var index = 1
        while index < arguments.count {
            if arguments[index] == "--spin" {
                spin = true
                index += 1
                continue
            }
            let value = index + 1 < arguments.count ? Int(arguments[index + 1]) ?? 0 : 0
            switch arguments[index] {
            case "--count": count = value
            case "--frames": frames = value
            case "--churn": churn = value
            default: break
            }
            index += 2
        }
    }
}

func color(_ hex: Int) -> CGColor {
    CGColor(
        srgbRed: CGFloat((hex >> 16) & 0xff) / 255,
        green: CGFloat((hex >> 8) & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255,
        alpha: 1
    )
}

enum Palette {
    static let background = color(0x0f172a)
    static let panel = color(0x1e293b)
    static let dim = color(0x334155)
    static let lit = color(0x22d3ee)
    static let done = color(0x4ade80)
    static let ink = color(0xe2e8f0)
    static let muted = color(0x94a3b8)
}

let padding: CGFloat = 16
let gap: CGFloat = 12
let tile: CGFloat = 44
let tileGap: CGFloat = 8
let lateFactor = 1.5

func percentile(_ sorted: [Double], _ fraction: Double) -> Double {
    guard !sorted.isEmpty else { return 0 }
    let rank = Int((fraction * Double(sorted.count)).rounded(.up))
    return sorted[min(max(rank, 1), sorted.count) - 1]
}

func label(_ string: String, size: CGFloat, color: CGColor, frame: CGRect) -> CATextLayer {
    let layer = CATextLayer()
    layer.string = string
    layer.font = NSFont.systemFont(ofSize: size)
    layer.fontSize = size
    layer.foregroundColor = color
    layer.contentsScale = NSScreen.main?.backingScaleFactor ?? 2
    layer.frame = frame
    return layer
}

final class TilesView: NSView {
    let options: Options
    var tiles: [CALayer] = []
    var states: [Bool] = []
    var litCount = 0
    var cursor = 0
    let counter: CATextLayer
    let bar = CALayer()
    var link: CADisplayLink?
    var frameStart: CFTimeInterval?
    var starts: [CFTimeInterval] = []
    var work: [Double] = []

    init(frame: NSRect, options: Options) {
        self.options = options
        let inner = frame.width - 2 * padding
        counter = label(
            "0 of \(options.count) lit", size: 14, color: Palette.muted,
            frame: CGRect(x: padding + 14, y: padding + 14 + 28 + 2, width: inner - 28, height: 18)
        )
        super.init(frame: frame)

        let root = CALayer()
        root.isGeometryFlipped = true
        root.backgroundColor = Palette.background
        layer = root
        wantsLayer = true

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let header = CALayer()
        header.frame = CGRect(x: padding, y: padding, width: inner, height: 76)
        header.backgroundColor = Palette.panel
        header.cornerRadius = 14
        root.addSublayer(header)
        root.addSublayer(
            label(
                "Aratu", size: 22, color: Palette.ink,
                frame: CGRect(x: padding + 14, y: padding + 14, width: inner - 28, height: 28)
            )
        )
        root.addSublayer(counter)

        bar.frame = CGRect(x: padding, y: padding + 76 + gap, width: inner, height: 10)
        bar.backgroundColor = Palette.panel
        bar.cornerRadius = 5
        root.addSublayer(bar)

        let top = padding + 76 + gap + 10 + gap
        let perRow = max(1, Int((inner + tileGap) / (tile + tileGap)))
        for index in 0..<options.count {
            let square = CALayer()
            square.frame = CGRect(
                x: padding + CGFloat(index % perRow) * (tile + tileGap),
                y: top + CGFloat(index / perRow) * (tile + tileGap),
                width: tile, height: tile
            )
            square.backgroundColor = Palette.dim
            square.cornerRadius = 10
            root.addSublayer(square)
            tiles.append(square)
            states.append(false)
        }
        CATransaction.commit()
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidMoveToWindow() {
        guard window != nil, link == nil else { return }
        let link = displayLink(target: self, selector: #selector(tick(_:)))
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
        guard !tiles.isEmpty else { return }

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if options.spin {
            let seconds = now - (starts.first ?? now)
            for (index, square) in tiles.enumerated() {
                let phase = Double(index)
                let turn = seconds * 1.5 + phase * 0.07
                let pulse = 0.85 + 0.15 * sin(seconds * 2.0 + phase * 0.13)
                square.setAffineTransform(
                    CGAffineTransform(rotationAngle: turn).scaledBy(x: pulse, y: pulse)
                )
            }
            CATransaction.commit()
            return
        }
        for _ in 0..<options.churn {
            cursor = (cursor * 1_103_515_245 + 12_345) % 2_147_483_648
            let index = cursor % tiles.count
            states[index].toggle()
            litCount += states[index] ? 1 : -1
            tiles[index].backgroundColor = states[index] ? Palette.lit : Palette.dim
        }
        counter.string = "\(litCount) of \(tiles.count) lit"
        bar.backgroundColor = litCount == tiles.count ? Palette.done : Palette.panel
        CATransaction.commit()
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
window.title = "AppKit: \(options.count) tiles"
window.contentView = TilesView(frame: frame, options: options)
window.center()
window.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)
app.run()
