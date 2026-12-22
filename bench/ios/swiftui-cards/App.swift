/// The `cards` example in SwiftUI: a `LazyVGrid` that changes inside `withAnimation`.
import SwiftUI

struct Card: View {
    let number: Int

    var body: some View {
        Text(String(number))
            .font(.system(size: 22, weight: .bold))
            .foregroundStyle(.white)
            .frame(width: 66, height: 66)
            .background(
                Color(Palette.faces[number % Palette.faces.count]),
                in: RoundedRectangle(cornerRadius: 14))
    }
}

struct Cards: View {
    @State private var table = Table(Int(option("--count") ?? 60))
    private let timer = Timer.publish(every: pace, on: .main, in: .common).autoconnect()
    private let columns = Array(repeating: GridItem(.fixed(66), spacing: 10), count: 5)

    var body: some View {
        ScrollView {
            LazyVGrid(columns: columns, alignment: .leading, spacing: 10) {
                ForEach(table.cards, id: \.self) { number in
                    Card(number: number).transition(.opacity.combined(with: .scale(scale: 0.4)))
                }
            }
            .padding(16)
        }
        .onReceive(timer) { _ in
            withAnimation(.spring(response: 0.4, dampingFraction: 0.8)) { table.deal() }
        }
        .onAppear { announceFirstFrame() }
    }
}

@main
struct CardsApp: App {
    var body: some Scene {
        WindowGroup { Cards() }
    }
}
