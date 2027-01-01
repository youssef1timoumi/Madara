import SwiftUI

/// Madara's face: awake while the computer is there, and asleep while it isn't.
struct Eyes: View {
    var awake: Bool
    var size = 1.0
    @State private var blink = false
    @State private var side = 0.0

    var body: some View {
        HStack(spacing: 9 * size) {
            ForEach(0..<2, id: \.self) { _ in
                if awake {
                    Capsule().fill(.white).frame(width: 6 * size, height: (blink ? 1.6 : 11) * size)
                } else {
                    Closed().stroke(.white.opacity(0.8), style: StrokeStyle(lineWidth: 1.9 * size, lineCap: .round)).frame(width: 9 * size, height: 3 * size)
                }
            }
        }
        .offset(x: awake ? side * size : 0)
        .frame(width: 40 * size, height: 14 * size)
        .animation(.spring(duration: 0.35), value: awake)
        .task(id: awake) {
            while awake, !Task.isCancelled {
                try? await Task.sleep(for: .seconds(.random(in: 2.5...5)))
                withAnimation(.easeInOut(duration: 0.07)) { blink = true }
                try? await Task.sleep(for: .milliseconds(110))
                withAnimation(.easeInOut(duration: 0.1)) { blink = false }
                withAnimation(.spring(duration: 0.4)) { side = [0, 0, -4, 4].randomElement()! }
            }
        }
        .accessibilityHidden(true)
    }

    private struct Closed: Shape {
        func path(in r: CGRect) -> Path {
            Path { p in
                p.move(to: CGPoint(x: r.minX, y: r.minY))
                p.addQuadCurve(to: CGPoint(x: r.maxX, y: r.minY), control: CGPoint(x: r.midX, y: r.maxY * 2))
            }
        }
    }
}
