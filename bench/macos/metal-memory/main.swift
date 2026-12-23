/// Prints the memory of the process, in JSON, after each step of starting Metal, and when the
/// driver gives it back.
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
var kinds = ["render"]
var arguments = CommandLine.arguments.dropFirst().makeIterator()
while let flag = arguments.next() {
    if flag == "--side", let value = arguments.next(), let number = Int(value) { side = number }
    if flag == "--kinds", let value = arguments.next() {
        kinds = value.split(separator: ",").map(String.init)
    }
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
    kernel void k(device uint *out [[buffer(0)]]) { out[0] = 1; }
    """
let library = try! device.makeLibrary(source: source, options: nil)
let pipelineDescriptor = MTLRenderPipelineDescriptor()
pipelineDescriptor.vertexFunction = library.makeFunction(name: "v")
pipelineDescriptor.fragmentFunction = library.makeFunction(name: "f")
pipelineDescriptor.colorAttachments[0].pixelFormat = .bgra8Unorm
let pipeline = try! device.makeRenderPipelineState(descriptor: pipelineDescriptor)
let kernel = try! device.makeComputePipelineState(function: library.makeFunction(name: "k")!)
steps.append(("pipelines", footprint()))
let textureDescriptor = MTLTextureDescriptor.texture2DDescriptor(
    pixelFormat: .bgra8Unorm, width: side, height: side, mipmapped: false)
textureDescriptor.usage = .renderTarget
textureDescriptor.storageMode = .private
let texture = device.makeTexture(descriptor: textureDescriptor)!
let buffer = device.makeBuffer(length: 4096)!
steps.append(("target", footprint()))

func run(_ kind: String) {
    let commands = queue.makeCommandBuffer()!
    switch kind {
    case "copy":
        let encoder = commands.makeBlitCommandEncoder()!
        encoder.fill(buffer: buffer, range: 0..<buffer.length, value: 1)
        encoder.endEncoding()
    case "compute":
        let encoder = commands.makeComputeCommandEncoder()!
        encoder.setComputePipelineState(kernel)
        encoder.setBuffer(buffer, offset: 0, index: 0)
        let one = MTLSize(width: 1, height: 1, depth: 1)
        encoder.dispatchThreadgroups(one, threadsPerThreadgroup: one)
        encoder.endEncoding()
    default:
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = texture
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].storeAction = .store
        let encoder = commands.makeRenderCommandEncoder(descriptor: pass)!
        encoder.setRenderPipelineState(pipeline)
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
    }
    commands.commit()
    commands.waitUntilCompleted()
}

for kind in kinds {
    for turn in 1...3 {
        run(kind)
        steps.append(("\(kind)_\(turn)", footprint()))
    }
}
let held = footprint()
let last = DispatchTime.now().uptimeNanoseconds
var elapsed = 0.0
while elapsed < 5_000 && footprint() > held - 10 {
    usleep(10_000)
    elapsed = Double(DispatchTime.now().uptimeNanoseconds - last) / 1e6
}
steps.append(("after_rest", footprint()))
let fields = steps.map { String(format: "\"%@_mb\":%.1f", $0.0, $0.1) }
print("{\"side\":\(side),\"given_back_ms\":\(Int(elapsed))," + fields.joined(separator: ",") + "}")
