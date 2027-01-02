import LinkCore
import SwiftUI
import UniformTypeIdentifiers

/// Madara in the share sheet: sends what's shared, shows how it goes and leaves.
@objc(ShareController)
final class ShareController: UIViewController {
    private let way = Way()
    private var task: Task<Void, Never>?

    override func viewDidLoad() {
        super.viewDidLoad()
        overrideUserInterfaceStyle = .dark
        view.backgroundColor = .clear
        let card = UIHostingController(rootView: Card(way: way) { [weak self] in self?.close() })
        card.view.backgroundColor = .clear
        addChild(card)
        card.view.frame = view.bounds
        card.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(card.view)
        card.didMove(toParent: self)
        task = Task { await send() }
    }

    private func close() {
        task?.cancel()
        extensionContext?.completeRequest(returningItems: nil)
    }

    private func send() async {
        let things = (extensionContext?.inputItems as? [NSExtensionItem] ?? []).flatMap { $0.attachments ?? [] }
        guard let pairing = Store.load() else {
            way.state = .failed("Open Madara and scan your computer's code first.")
            return
        }
        way.name = pairing.name
        let computer = Computer(pairing, phone: UIDevice.current.name)
        do {
            let all = Double(things.count)
            for (i, thing) in things.enumerated() {
                let (file, text) = try await copy(thing)
                defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
                way.state = .sending(Double(i) / all)
                try await computer.send(file, as: file.lastPathComponent, text: text) { [way] part in
                    Task { @MainActor in way.sent((Double(i) + part) / all) }
                }
            }
            way.state = .done(things.count)
            UINotificationFeedbackGenerator().notificationOccurred(.success)
            try await Task.sleep(for: .seconds(1.1))
            close()
        } catch is CancellationError {
        } catch { way.state = .failed(error.localizedDescription) }
    }

    /// A copy of what's shared, for the one it gives is gone right after, and whether it's a link or a text.
    private func copy(_ thing: NSItemProvider) async throws -> (URL, Bool) {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let kinds = thing.registeredTypeIdentifiers.filter { UTType($0)?.conforms(to: .data) ?? false }
        let picture = kinds.first { UTType($0)?.conforms(to: .image) ?? false }
        if picture == nil, !kinds.contains(UTType.fileURL.identifier), let text = await text(thing) {
            let to = folder.appendingPathComponent("Text.txt")
            try Data(text.utf8).write(to: to)
            return (to, true)
        }
        // JPEG before HEIC, which not every computer opens.
        let kind = kinds.first { $0 == UTType.jpeg.identifier || $0 == UTType.png.identifier } ?? picture ?? kinds.first
        if let kind {
            return (try await withCheckedThrowingContinuation { done in
                thing.loadFileRepresentation(forTypeIdentifier: kind) { url, error in
                    guard let url else { return done.resume(throwing: error ?? CocoaError(.fileReadUnknown)) }
                    done.resume(with: Result {
                        let to = folder.appendingPathComponent(url.lastPathComponent)
                        try FileManager.default.copyItem(at: url, to: to)
                        return to
                    })
                }
            }, false)
        }
        // A screenshot that was never saved is only a picture in memory.
        return (try await withCheckedThrowingContinuation { done in
            _ = thing.loadObject(ofClass: UIImage.self) { image, error in
                guard let png = (image as? UIImage)?.pngData() else { return done.resume(throwing: error ?? CocoaError(.fileReadUnknown)) }
                done.resume(with: Result {
                    let to = folder.appendingPathComponent("Screenshot.png")
                    try png.write(to: to)
                    return to
                })
            }
        }, false)
    }

    private func text(_ thing: NSItemProvider) async -> String? {
        if thing.hasItemConformingToTypeIdentifier(UTType.url.identifier) {
            let url: URL? = await withCheckedContinuation { done in _ = thing.loadObject(ofClass: URL.self) { url, _ in done.resume(returning: url) } }
            if let url, !url.isFileURL { return url.absoluteString }
        }
        // A text that has a name is a file.
        guard thing.suggestedName == nil, thing.canLoadObject(ofClass: String.self) else { return nil }
        return await withCheckedContinuation { done in _ = thing.loadObject(ofClass: String.self) { text, _ in done.resume(returning: text) } }
    }
}

@MainActor
final class Way: ObservableObject {
    enum State: Equatable { case sending(Double), done(Int), failed(String) }
    @Published var state = State.sending(0)
    @Published var name = "your computer"

    func sent(_ part: Double) {
        if case .sending(let before) = state, part > before { state = .sending(part) }
    }
}

private struct Card: View {
    @ObservedObject var way: Way
    let close: () -> Void

    var body: some View {
        VStack {
            Spacer()
            VStack(spacing: 16) {
                switch way.state {
                case .sending(let part):
                    Text("Sending to \(way.name)").font(.headline)
                    ProgressView(value: part).tint(.white)
                    Button("Cancel", action: close).foregroundStyle(.secondary)
                case .done(let n):
                    Image(systemName: "checkmark.circle.fill").font(.system(size: 38)).foregroundStyle(.green)
                    Text(n == 1 ? "It's on \(way.name)" : "\(n) things are on \(way.name)").font(.headline)
                case .failed(let why):
                    Text("That didn't work").font(.headline)
                    Text(why).font(.subheadline).foregroundStyle(.secondary).multilineTextAlignment(.center)
                    Button("Close", action: close).font(.headline)
                }
            }
            .frame(maxWidth: .infinity).padding(26)
            .background(Color(white: 0.09), in: .rect(cornerRadius: 30))
            .padding(14)
        }
        .animation(.spring(duration: 0.35), value: way.state)
    }
}
