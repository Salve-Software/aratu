import Notes
import SwiftUI

/// A screen of Aratu in SwiftUI.
struct NotesView: UIViewControllerRepresentable {
    var value: Any?
    var onClose: () -> Void

    func makeUIViewController(context: Context) -> AratuViewController {
        AratuViewController(value: value)
    }

    func updateUIViewController(_ controller: AratuViewController, context: Context) {
        controller.value = value
        controller.onClose = onClose
    }
}

struct TripView: View {
    @State private var showsNotes = false

    var body: some View {
        List {
            Button("Notes for the beach") { showsNotes = true }
        }
        .navigationTitle("SwiftUI")
        .fullScreenCover(isPresented: $showsNotes) {
            NotesView(value: ["search": "beach"]) { showsNotes = false }
                .ignoresSafeArea()
        }
    }
}
