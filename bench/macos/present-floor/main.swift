import AppKit
import IOSurface
import Metal
import QuartzCore

let usage = "usage: present-floor <idle|layer|layers|offscreen|unretained|surface|surface-async|surface-nowait|cpu|metal|metal-link> <frames>"
guard CommandLine.arguments.count == 3, let frameLimit = Int(CommandLine.arguments[2]) else {
    FileHandle.standardError.write(Data((usage + "\n").utf8))
    exit(2)
}
let limit = frameLimit
let mode = CommandLine.arguments[1]
let (width, height) = (864, 1800)
let device = MTLCreateSystemDefaultDevice()!
let queue = device.makeCommandQueue()!

func makeSurface() -> IOSurface {
    IOSurface(properties: [
        .width: width, .height: height, .bytesPerElement: 4,
        .pixelFormat: 0x4247_5241 as UInt32,
    ])!
}

func makeTarget(_ surface: IOSurface) -> MTLTexture {
    let descriptor = MTLTextureDescriptor.texture2DDescriptor(
        pixelFormat: .bgra8Unorm, width: width, height: height, mipmapped: false)
    descriptor.usage = [.renderTarget]
    let reference = unsafeBitCast(surface, to: IOSurfaceRef.self)
    return device.makeTexture(descriptor: descriptor, iosurface: reference, plane: 0)!
}

final class FloorView: NSView, CAMetalDisplayLinkDelegate {
    let metal = CAMetalLayer()
    let plain = CALayer()
    let small = CALayer()
    var many: [CALayer] = []
    var surfaces: [IOSurface] = []
    var targets: [MTLTexture] = []
    var link: CADisplayLink?
    var metalLink: CAMetalDisplayLink?
    var frames = 0

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        if mode == "metal" || mode == "metal-link" {
            metal.device = device
            metal.pixelFormat = .bgra8Unorm
            metal.framebufferOnly = true
            metal.maximumDrawableCount = 2
            metal.drawableSize = CGSize(width: width, height: height)
            layer = metal
        } else {
            plain.frame = frame
            plain.contentsScale = 2
            small.frame = CGRect(x: 20, y: 20, width: 44, height: 44)
            plain.addSublayer(small)
            for index in 0..<9 {
                let tile = CALayer()
                tile.frame = CGRect(x: 20 + 52 * index % 364, y: 80 + 52 * (index / 7), width: 44, height: 44)
                tile.cornerRadius = 10
                plain.addSublayer(tile)
                many.append(tile)
            }
            layer = plain
        }
        if ["offscreen", "unretained", "surface", "surface-async", "surface-nowait", "cpu"].contains(mode) {
            surfaces = [makeSurface(), makeSurface(), makeSurface()]
            targets = surfaces.map(makeTarget)
        }
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidMoveToWindow() {
        guard window != nil, link == nil, metalLink == nil else { return }
        if mode == "metal-link" {
            let link = CAMetalDisplayLink(metalLayer: metal)
            link.preferredFrameRateRange = CAFrameRateRange(minimum: 120, maximum: 120, preferred: 120)
            link.delegate = self
            link.add(to: .main, forMode: .common)
            metalLink = link
            return
        }
        link = displayLink(target: self, selector: #selector(tick))
        link?.preferredFrameRateRange = CAFrameRateRange(minimum: 120, maximum: 120, preferred: 120)
        link?.add(to: .main, forMode: .common)
    }

    var shade: Double { Double(frames % 100) / 100 }

    func metalDisplayLink(_ link: CAMetalDisplayLink, needsUpdate update: CAMetalDisplayLink.Update) {
        let commands = clear(update.drawable.texture)
        commands.present(update.drawable)
        commands.commit()
        advance()
    }

    func show(_ surface: IOSurface) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        plain.contents = surface
        CATransaction.commit()
    }

    func advance() {
        frames += 1
        if frames >= limit { exit(0) }
    }

    func clear(_ texture: MTLTexture, unretained: Bool = false) -> MTLCommandBuffer {
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = texture
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].clearColor = MTLClearColor(red: shade, green: 0.2, blue: 0.3, alpha: 1)
        pass.colorAttachments[0].storeAction = .store
        let commands = unretained ? queue.makeCommandBufferWithUnretainedReferences()! : queue.makeCommandBuffer()!
        commands.makeRenderCommandEncoder(descriptor: pass)!.endEncoding()
        return commands
    }

    @objc func tick() {
        switch mode {
        case "metal":
            guard let drawable = metal.nextDrawable() else { return }
            let commands = clear(drawable.texture)
            commands.present(drawable)
            commands.commit()
        case "surface":
            let commands = clear(targets[frames % 3])
            commands.commit()
            commands.waitUntilScheduled()
            show(surfaces[frames % 3])
        case "surface-async":
            let surface = surfaces[frames % 3]
            let commands = clear(targets[frames % 3])
            commands.addScheduledHandler { [self] _ in show(surface) }
            commands.commit()
        case "surface-nowait":
            clear(targets[frames % 3]).commit()
            show(surfaces[frames % 3])
        case "cpu":
            let surface = surfaces[frames % 3]
            surface.lock(options: [], seed: nil)
            let stride = surface.bytesPerRow
            let value = UInt8(frames % 200)
            for row in 0..<44 {
                memset(surface.baseAddress + (200 + row) * stride + 400, Int32(value), 44 * 4)
            }
            surface.unlock(options: [], seed: nil)
            show(surface)
        case "offscreen":
            clear(targets[frames % 3]).commit()
        case "unretained":
            clear(targets[frames % 3], unretained: true).commit()
        case "layers":
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            for tile in many {
                tile.backgroundColor = CGColor(red: shade, green: 0.4, blue: 0.3, alpha: 1)
            }
            CATransaction.commit()
        case "layer":
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            small.backgroundColor = CGColor(red: shade, green: 0.2, blue: 0.3, alpha: 1)
            CATransaction.commit()
        default:
            break
        }
        advance()
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let frame = NSRect(x: 0, y: 0, width: 432, height: 900)
let window = NSWindow(
    contentRect: frame, styleMask: [.titled, .closable], backing: .buffered, defer: false)
window.title = "present-floor \(mode)"
window.contentView = FloorView(frame: frame)
window.center()
window.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)
app.run()
