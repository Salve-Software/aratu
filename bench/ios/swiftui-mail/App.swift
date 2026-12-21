/// SwiftUI arm of `examples/mail`: a `List` in a `NavigationStack`.
import SwiftUI

struct Face: View {
    let index: Int

    var body: some View {
        Text(Message.initials(index))
            .font(.system(size: 16, weight: .bold))
            .foregroundStyle(.white)
            .frame(width: 44, height: 44)
            .background(Color(Message.face(index)), in: Circle())
    }
}

struct Entry: View {
    let index: Int
    let unread: Bool

    var body: some View {
        VStack(spacing: 0) {
            HStack(alignment: .top, spacing: 12) {
                Face(index: index)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        if unread {
                            Circle().fill(Color(Palette.accent)).frame(width: 8, height: 8)
                        }
                        Text(Message.sender(index))
                            .font(.system(size: 16, weight: .bold))
                            .foregroundStyle(Color(Palette.ink))
                        Spacer(minLength: 0)
                        Text(Message.time(index))
                            .font(.system(size: 13))
                            .foregroundStyle(Color(Palette.muted))
                    }
                    Text(Message.subject(index))
                        .font(.system(size: 14))
                        .foregroundStyle(Color(Palette.ink))
                        .lineLimit(1)
                    Text(Message.preview(index))
                        .font(.system(size: 14))
                        .foregroundStyle(Color(Palette.muted))
                        .lineLimit(1)
                }
            }
            .padding(12)
            Spacer(minLength: 0)
            Rectangle().fill(Color(Palette.line)).frame(height: 1)
        }
        .frame(height: 88)
        .contentShape(Rectangle())
    }
}

struct Reading: View {
    let index: Int
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Button("‹ Inbox") { dismiss() }.font(.system(size: 17)).padding(8)
                Spacer()
            }
            .frame(height: 48)
            .background(Color(Palette.bar))
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    Text(Message.subject(index))
                        .font(.system(size: 26, weight: .bold))
                        .foregroundStyle(Color(Palette.ink))
                    HStack(spacing: 12) {
                        Face(index: index)
                        VStack(alignment: .leading) {
                            Text(Message.sender(index))
                                .font(.system(size: 16, weight: .bold))
                                .foregroundStyle(Color(Palette.ink))
                            Text("to me")
                                .font(.system(size: 14))
                                .foregroundStyle(Color(Palette.muted))
                        }
                        Spacer()
                        Text(Message.time(index))
                            .font(.system(size: 13))
                            .foregroundStyle(Color(Palette.muted))
                    }
                    ForEach(Array(Message.body(index).enumerated()), id: \.offset) { _, text in
                        Text(text)
                            .font(.system(size: 17))
                            .lineSpacing(4.7)
                            .foregroundStyle(Color(Palette.body))
                    }
                }
                .padding(20)
            }
        }
        .background(.white)
        .toolbar(.hidden, for: .navigationBar)
    }
}

/// The scroll view that backs a `List`, once it is in a window.
struct Backing: UIViewRepresentable {
    let found: (UIScrollView) -> Void

    func makeUIView(context: Context) -> UIView {
        let view = UIView()
        DispatchQueue.main.async {
            var above = view.superview
            while let here = above, !(here is UIScrollView) { above = here.superview }
            if let scroll = above as? UIScrollView { found(scroll) }
        }
        return view
    }

    func updateUIView(_: UIView, context: Context) {}
}

struct Inbox: View {
    @State private var opened: Set<Int> = []
    @State private var path: [Int] = []
    @State private var thrower: Thrower?

    /// Opens a message or goes back from it, over and over.
    private func turn(_ every: Double, _ step: Int) {
        DispatchQueue.main.asyncAfter(deadline: .now() + every) {
            path = step % 2 == 0 ? [step / 2] : []
            turn(every, step + 1)
        }
    }

    private func drive(_ scroll: UIScrollView) {
        guard thrower == nil else { return }
        thrower = option("--fling").map { Thrower(scroll, speed: $0) }
    }

    var body: some View {
        NavigationStack(path: $path) {
            VStack(spacing: 0) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Inbox")
                        .font(.system(size: 32, weight: .bold))
                        .foregroundStyle(Color(Palette.ink))
                    Text("\(Message.count - opened.count) unread")
                        .font(.system(size: 14))
                        .foregroundStyle(Color(Palette.muted))
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(EdgeInsets(top: 16, leading: 16, bottom: 12, trailing: 16))
                .background(Color(Palette.bar))
                List(0..<Message.count, id: \.self) { index in
                    Entry(index: index, unread: !opened.contains(index))
                        .listRowInsets(EdgeInsets())
                        .listRowSeparator(.hidden)
                        .background { if index == 0 { Backing(found: drive) } }
                        .onTapGesture {
                            opened.insert(index)
                            path.append(index)
                        }
                }
                .listStyle(.plain)
                .environment(\.defaultMinListRowHeight, 88)
            }
            .toolbar(.hidden, for: .navigationBar)
            .navigationDestination(for: Int.self) { Reading(index: $0) }
        }
        .onAppear {
            announceFirstFrame()
            if let every = option("--pages") { turn(every / 1_000, 0) }
        }
        .preferredColorScheme(.light)
    }
}

@main
struct MailApp: App {
    var body: some SwiftUI.Scene {
        WindowGroup { Inbox() }
    }
}
