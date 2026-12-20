/// Braço nativo do cenário `rects`: um CALayer por quad, movidos pelo Core Animation.
import AppKit
import QuartzCore

struct Options {
    var count = 100_000
    var frames = 600
    var churn = 0

    init(arguments: [String]) {
        var index = 1
        while index + 1 < arguments.count {
            let value = Int(arguments[index + 1]) ?? 0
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

let cell: CGFloat = 24
let gap: CGFloat = 4
let radius: CGFloat = 5
let lateFactor = 1.5

func home(_ index: Int, _ columns: Int) -> CGRect {
    let column = CGFloat(index % columns)
    let row = CGFloat(index / columns)
    return CGRect(x: column * cell + gap / 2, y: row * cell + gap / 2, width: cell - gap, height: cell - gap)
}

func hue(_ degrees: CGFloat) -> CGColor {
    let saturation: CGFloat = 0.70
    let lightness: CGFloat = 0.58
    let chroma = (1 - abs(2 * lightness - 1)) * saturation
    let sector = degrees / 60
    let second = chroma * (1 - abs(sector.truncatingRemainder(dividingBy: 2) - 1))
    let rgb: (CGFloat, CGFloat, CGFloat)
    switch Int(sector) {
    case 0: rgb = (chroma, second, 0)
    case 1: rgb = (second, chroma, 0)
    case 2: rgb = (0, chroma, second)
    case 3: rgb = (0, second, chroma)
    case 4: rgb = (second, 0, chroma)
    default: rgb = (chroma, 0, second)
    }
    let lift = lightness - chroma / 2
    return CGColor(srgbRed: rgb.0 + lift, green: rgb.1 + lift, blue: rgb.2 + lift, alpha: 1)
}

func percentile(_ sorted: [Double], _ fraction: Double) -> Double {
    guard !sorted.isEmpty else { return 0 }
    let rank = Int((fraction * Double(sorted.count)).rounded(.up))
    return sorted[min(max(rank, 1), sorted.count) - 1]
}

final class BoardView: NSView {
    let options: Options
    let columns: Int
    let board = CALayer()
    let cursor = CALayer()
    var quads: [CALayer] = []
    var link: CADisplayLink?
    var epoch: CFTimeInterval = 0
    var frameStart: CFTimeInterval?
    var starts: [CFTimeInterval] = []
    var work: [Double] = []

    init(frame: NSRect, options: Options) {
        self.options = options
        columns = max(1, Int(Double(options.count).squareRoot().rounded(.up)))
        super.init(frame: frame)

        let root = CALayer()
        root.isGeometryFlipped = true
        root.backgroundColor = CGColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 1)
        layer = root
        wantsLayer = true

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        board.anchorPoint = .zero
        root.addSublayer(board)
        quads.reserveCapacity(options.count)
        for index in 0..<options.count {
            let quad = CALayer()
            quad.frame = home(index, columns)
            let column = index % columns
            let row = index / columns
            let degrees = (CGFloat(column) * 2.3 + CGFloat(row) * 4.1).truncatingRemainder(dividingBy: 360)
            quad.backgroundColor = hue(degrees)
            quad.cornerRadius = radius
            if (column + row) % 7 == 0 {
                quad.borderWidth = 1.5
                quad.borderColor = CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 200 / 255)
            }
            board.addSublayer(quad)
            quads.append(quad)
        }
        cursor.bounds = CGRect(x: 0, y: 0, width: 60, height: 60)
        cursor.backgroundColor = CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1)
        cursor.cornerRadius = 14
        cursor.borderWidth = 2
        cursor.borderColor = CGColor(srgbRed: 249 / 255, green: 115 / 255, blue: 22 / 255, alpha: 1)
        root.addSublayer(cursor)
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
        if starts.isEmpty { epoch = now }
        starts.append(now)
        frameStart = now
        let seconds = now - epoch

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let reach: CGFloat = 300
        board.position = CGPoint(x: -reach * (1 + sin(seconds * 0.9)), y: -reach * (1 + cos(seconds * 0.7)))
        cursor.position = CGPoint(
            x: bounds.width / 2 + 150 * cos(seconds * 2),
            y: bounds.height / 2 + 150 * sin(seconds * 2)
        )
        for index in 0..<min(options.churn, quads.count) {
            let rest = home(index, columns)
            let phase = seconds * 3 + Double(index)
            quads[index].position = CGPoint(x: rest.midX + 3 * sin(phase), y: rest.midY + 3 * cos(phase))
        }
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

let frame = NSRect(x: 0, y: 0, width: 1200, height: 800)
let window = NSWindow(
    contentRect: frame, styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false
)
window.title = "AppKit: \(options.count) layers"
window.contentView = BoardView(frame: frame, options: options)
window.center()
window.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)
app.run()
