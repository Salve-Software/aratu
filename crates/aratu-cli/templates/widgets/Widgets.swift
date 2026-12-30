// The widgets of an app that is written with Aratu. The Rust code of the app draws them, and this shows the pictures.
import SwiftUI
import WidgetKit

struct Moment: TimelineEntry {
    let date: Date
    let room: CGSize
}

struct Told: Decodable {
    let label: String
    let background: [Double]
    let opens: String?
    let changes_at: Double?
    let links: [Link]

    struct Link: Decodable {
        let opens: String
        let label: String
        let frame: [CGFloat]
    }
}

struct Look {
    let pixelsPerPoint: CGFloat
    let textScale: CGFloat
    let isDark: Bool
    // For what is told beside a picture that nobody sees, as an extension has little memory.
    static let hidden = Look(pixelsPerPoint: 0.1, textScale: 1, isDark: false)
}

final class Drawing {
    private(set) var image: UIImage?
    private(set) var told: Told?
    private let look: Look

    init(name: String, size: WidgetFamily, at moment: Moment, look: Look) {
        self.look = look
        let sizes: [WidgetFamily: UInt8] = [.systemSmall: 0, .systemMedium: 1, .systemLarge: 2]
        name.withCString { name in
            var request = AratuRequest(
                name: name,
                width: Float(moment.room.width),
                height: Float(moment.room.height),
                pixelsPerPoint: Float(look.pixelsPerPoint),
                textScale: Float(look.textScale),
                unixMillis: Int64(moment.date.timeIntervalSince1970 * 1000),
                size: sizes[size] ?? 1,
                isDark: look.isDark
            )
            let own = Unmanaged.passUnretained(self).toOpaque()
            aratu_draw_widget(&request, own) { own, drawn in
                let drawing = Unmanaged<Drawing>.fromOpaque(own).takeUnretainedValue()
                drawing.take(drawn.pointee)
            }
        }
    }

    // The picture keeps the pixels of Rust.
    private func take(_ drawn: AratuDrawn) {
        told = try? JSONDecoder().decode(Told.self, from: Data(String(cString: drawn.told).utf8))
        let (width, height) = (Int(drawn.width), Int(drawn.height))
        guard let provider = CGDataProvider(
                dataInfo: drawn.owner, data: drawn.pixels, size: width * height * 4, releaseData: drawn.release),
            let picture = CGImage(
                width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: width * 4,
                space: CGColorSpace(name: CGColorSpace.sRGB)!,
                bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
                provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
        else { return }
        image = UIImage(cgImage: picture, scale: look.pixelsPerPoint, orientation: .up)
    }
}

struct Times: TimelineProvider {
    let name: String
    private static let most = 12

    func placeholder(in context: Context) -> Moment {
        Moment(date: .now, room: context.displaySize)
    }

    func getSnapshot(in context: Context, completion: @escaping (Moment) -> Void) {
        completion(placeholder(in: context))
    }

    // Each picture says when it becomes another one.
    func getTimeline(in context: Context, completion: @escaping (Timeline<Moment>) -> Void) {
        var moments = [placeholder(in: context)]
        var goesOn = true
        while goesOn && moments.count < Self.most {
            let last = moments[moments.count - 1]
            let changes = autoreleasepool {
                Drawing(name: name, size: context.family, at: last, look: .hidden).told?.changes_at
            }
            let next = changes.map { Date(timeIntervalSince1970: $0 / 1000) }
            goesOn = next.map { $0 > last.date } ?? false
            if goesOn, let next {
                moments.append(Moment(date: next, room: last.room))
            }
        }
        completion(Timeline(entries: moments, policy: goesOn ? .atEnd : .never))
    }
}

struct Picture: View {
    let name: String
    let moment: Moment
    @Environment(\.widgetFamily) private var size
    @Environment(\.colorScheme) private var scheme
    @Environment(\.displayScale) private var scale
    @Environment(\.sizeCategory) private var letters

    var body: some View {
        let drawing = Drawing(name: name, size: size, at: moment, look: look)
        let told = drawing.told
        ZStack(alignment: .topLeading) {
            if let image = drawing.image {
                Image(uiImage: image).resizable().accessibilityLabel(told?.label ?? "")
            }
            ForEach(Array((told?.links ?? []).enumerated()), id: \.offset) { _, link in
                if let address = URL(string: link.opens) {
                    SwiftUI.Link(destination: address) { Color.clear.contentShape(Rectangle()) }
                        .frame(width: link.frame[2], height: link.frame[3])
                        .offset(x: link.frame[0], y: link.frame[1])
                        .accessibilityLabel(link.label)
                }
            }
        }
        .environment(\.layoutDirection, .leftToRight)
        .widgetURL(told?.opens.flatMap(URL.init(string:)))
        .containerBackground(for: .widget) { color(told?.background) }
    }

    private var look: Look {
        let category = UIContentSizeCategory(letters)
        let traits = UITraitCollection(preferredContentSizeCategory: category)
        let text = UIFontMetrics.default.scaledValue(for: 100, compatibleWith: traits)
        return Look(pixelsPerPoint: scale, textScale: text / 100, isDark: scheme == .dark)
    }

    private func color(_ parts: [Double]?) -> Color {
        guard let part = parts?.map({ $0 / 255 }) else { return .clear }
        return Color(.sRGB, red: part[0], green: part[1], blue: part[2], opacity: part[3])
    }
}

func drawn(
    _ name: String, _ title: LocalizedStringKey, _ about: LocalizedStringKey, _ sizes: [WidgetFamily]
) -> some WidgetConfiguration {
    StaticConfiguration(kind: name, provider: Times(name: name)) { moment in
        Picture(name: name, moment: moment)
    }
    .configurationDisplayName(title)
    .description(about)
    .supportedFamilies(sizes)
    .contentMarginsDisabled()
}
