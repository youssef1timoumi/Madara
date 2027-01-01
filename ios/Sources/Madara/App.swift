import SwiftUI

@main
struct MadaraApp: App {
    @StateObject private var model = Model()
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            Root()
                .environmentObject(model)
                .preferredColorScheme(.dark)
                .tint(.white)
                // The Camera app opens the code's link with this.
                .onOpenURL { model.scanned($0.absoluteString) }
                .onChange(of: phase, initial: true) { _, now in model.active(now == .active) }
        }
    }
}

struct Root: View {
    @EnvironmentObject private var model: Model

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            if model.linked { ShelfView() } else { Welcome() }
        }
        .animation(.spring(duration: 0.45), value: model.linked)
        .alert("That didn't work", isPresented: Binding(get: { model.trouble != nil }, set: { if !$0 { model.trouble = nil } })) {
            Button("OK") {}
        } message: { Text(model.trouble ?? "") }
    }
}
