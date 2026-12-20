/// Process footprint at each step of starting Metal: device, queue, pipeline, a render target of
/// `--side` pixels, and three frames into it. Prints one line of JSON.
import Foundation
import Metal

func footprint() -> Double {
    var info = task_vm_info_data_t()
    var count = mach_msg_type_number_t(
        MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
    let result = withUnsafeMutablePointer(to: &info) {
        $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
            task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count)
        }
    }
    return result == KERN_SUCCESS ? Double(info.phys_footprint) / 1e6 : 0
}

var side = 64
var arguments = CommandLine.arguments.dropFirst().makeIterator()
while let flag = arguments.next() {
    if flag == "--side", let value = arguments.next(), let number = Int(value) { side = number }
}

var steps: [(String, Double)] = [("start", footprint())]
let device = MTLCreateSystemDefaultDevice()!
steps.append(("device", footprint()))
let queue = device.makeCommandQueue()!
steps.append(("queue", footprint()))
let source = """
    #include <metal_stdlib>
    using namespace metal;
    vertex float4 v(uint i [[vertex_id]]) { return float4(0); }
    fragment float4 f() { return float4(1); }
    """
let library = try! device.makeLibrary(source: source, options: nil)
let pipelineDescriptor = MTLRenderPipelineDescriptor()
pipelineDescriptor.vertexFunction = library.makeFunction(name: "v")
pipelineDescriptor.fragmentFunction = library.makeFunction(name: "f")
pipelineDescriptor.colorAttachments[0].pixelFormat = .bgra8Unorm
let pipeline = try! device.makeRenderPipelineState(descriptor: pipelineDescriptor)
steps.append(("pipeline", footprint()))
let textureDescriptor = MTLTextureDescriptor.texture2DDescriptor(
    pixelFormat: .bgra8Unorm, width: side, height: side, mipmapped: false)
textureDescriptor.usage = .renderTarget
textureDescriptor.storageMode = .private
let texture = device.makeTexture(descriptor: textureDescriptor)!
steps.append(("target", footprint()))
for frame in 1...3 {
    let commands = queue.makeCommandBuffer()!
    let pass = MTLRenderPassDescriptor()
    pass.colorAttachments[0].texture = texture
    pass.colorAttachments[0].loadAction = .clear
    pass.colorAttachments[0].storeAction = .store
    let encoder = commands.makeRenderCommandEncoder(descriptor: pass)!
    encoder.setRenderPipelineState(pipeline)
    encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
    encoder.endEncoding()
    commands.commit()
    commands.waitUntilCompleted()
    steps.append(("frame_\(frame)", footprint()))
}
let fields = steps.map { String(format: "\"%@_mb\":%.1f", $0.0, $0.1) }
print("{\"side\":\(side)," + fields.joined(separator: ",") + "}")
