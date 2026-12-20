import AppKit
import IOSurface
import Metal
import QuartzCore

let usage = "usage: present-floor <idle|layer|offscreen|surface|metal> <frames>"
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

final class FloorView: NSView {
    let metal = CAMetalLayer()
    let plain = CALayer()
    let small = CALayer()
    var surfaces: [IOSurface] = []
    var targets: [MTLTexture] = []
    var link: CADisplayLink?
    var frames = 0

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        if mode == "metal" {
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
            layer = plain
        }
        if mode == "offscreen" || mode == "surface" {
            surfaces = [makeSurface(), makeSurface()]
            targets = surfaces.map(makeTarget)
        }
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidMoveToWindow() {
        guard window != nil, link == nil else { return }
        link = displayLink(target: self, selector: #selector(tick))
        link?.preferredFrameRateRange = CAFrameRateRange(minimum: 120, maximum: 120, preferred: 120)
        link?.add(to: .main, forMode: .common)
    }

    var shade: Double { Double(frames % 100) / 100 }

    func clear(_ texture: MTLTexture) -> MTLCommandBuffer {
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = texture
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].clearColor = MTLClearColor(red: shade, green: 0.2, blue: 0.3, alpha: 1)
        pass.colorAttachments[0].storeAction = .store
        let commands = queue.makeCommandBuffer()!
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
            let commands = clear(targets[frames % 2])
            commands.commit()
            commands.waitUntilScheduled()
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            plain.contents = surfaces[frames % 2]
            CATransaction.commit()
        case "offscreen":
            clear(targets[frames % 2]).commit()
        case "layer":
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            small.backgroundColor = CGColor(red: shade, green: 0.2, blue: 0.3, alpha: 1)
            CATransaction.commit()
        default:
            break
        }
        frames += 1
        if frames >= limit { exit(0) }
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
