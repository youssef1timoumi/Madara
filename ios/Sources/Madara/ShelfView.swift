import LinkCore
import PhotosUI
import QuickLook
import QuickLookThumbnailing
import SwiftUI

/// What both share, and the ways to send more.
struct ShelfView: View {
    @EnvironmentObject private var model: Model
    @Environment(\.scenePhase) private var phase
    @StateObject private var latest = Latest()
    @State private var picked: [PhotosPickerItem] = []
    @State private var picksFiles = false
    @State private var preparing = false
    @State private var shown: URL?
    @State private var scans = false
    @State private var unlinks = false

    private var theirs: [Shared] { model.items.filter { !$0.mine } }
    private var mine: [Shared] { model.items.filter(\.mine) }

    var body: some View {
        ScrollView {
            VStack(spacing: 14) {
                head
                screenshot
                HStack(spacing: 12) {
                    PhotosPicker(selection: $picked, maxSelectionCount: 30, matching: .any(of: [.images, .videos]), preferredItemEncoding: .compatible) {
                        big("Photos", "photo.on.rectangle.angled")
                    }
                    Button { picksFiles = true } label: { big("Files", "folder") }
                }
                .buttonStyle(Press())
                .disabled(preparing)
                .opacity(preparing ? 0.6 : 1)
                copied
                ForEach(model.sending) { way in
                    HStack(spacing: 14) {
                        Ring(part: way.part)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(way.name).font(.subheadline.weight(.semibold)).lineLimit(1).truncationMode(.middle)
                            Text("Sending… \(Int(way.part * 100))%").font(.caption).foregroundStyle(.secondary).monospacedDigit()
                        }
                        Spacer()
                        Button { model.stop(way.id) } label: { Image(systemName: "xmark.circle.fill").font(.title3).foregroundStyle(.secondary) }
                            .accessibilityLabel("Stop sending \(way.name)")
                    }
                    .padding(14).background(Color(white: 0.09), in: .rect(cornerRadius: 22))
                }
                shelf("From your computer", theirs)
                shelf("From this iPhone", mine)
                if model.items.isEmpty, model.sending.isEmpty { empty }
            }
            .padding(.horizontal, 18).padding(.bottom, 40)
        }
        .refreshable { model.retry() }
        .onChange(of: phase, initial: true) { _, now in if now == .active { latest.look() } }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.userDidTakeScreenshotNotification)) { _ in
            Task {
                // It takes a moment to be in Photos.
                try? await Task.sleep(for: .seconds(1.5))
                latest.look()
            }
        }
        .onChange(of: picked) { _, all in
            guard !all.isEmpty else { return }
            picked = []
            prepare {
                var urls: [URL] = []
                for item in all {
                    urls.append(try await Picked.file(item))
                }
                return urls
            }
        }
        .fileImporter(isPresented: $picksFiles, allowedContentTypes: [.item], allowsMultipleSelection: true) { result in
            guard case .success(let urls) = result else { return }
            prepare {
                try urls.map { url in
                    let open = url.startAccessingSecurityScopedResource()
                    defer { if open { url.stopAccessingSecurityScopedResource() } }
                    return try Files.copy(url)
                }
            }
        }
        .quickLookPreview($shown)
        .sheet(isPresented: $scans) { Scan() }
        .confirmationDialog("Unlink \(model.pairing?.name ?? "your computer")?", isPresented: $unlinks, titleVisibility: .visible) {
            Button("Unlink", role: .destructive) { model.unlink() }
        } message: { Text("To link it again you scan its code again. What you saved stays.") }
    }

    /// Gets files ready away from the screen, and sends them.
    private func prepare(_ get: @escaping () async throws -> [URL]) {
        preparing = true
        Task {
            do { model.send(try await Task.detached { try await get() }.value) } catch { model.trouble = error.localizedDescription }
            preparing = false
        }
    }

    private var head: some View {
        HStack(spacing: 14) {
            Eyes(awake: model.link == .here)
                .padding(.horizontal, 12).padding(.vertical, 14)
                .background(Color(white: 0.11), in: .capsule)
            VStack(alignment: .leading, spacing: 2) {
                Text(model.pairing?.name ?? "Your computer").font(.title3.bold()).lineLimit(1)
                HStack(spacing: 6) {
                    Circle().fill(model.link == .here ? .green : model.link == .looking ? .yellow : .gray).frame(width: 7, height: 7)
                    Text(model.link == .here ? "Connected" : model.link == .looking ? "Looking for it…" : "Can't reach it").font(.subheadline).foregroundStyle(.secondary)
                }
            }
            Spacer()
            Menu {
                Button("Look again", systemImage: "arrow.clockwise") { model.retry() }
                Button("Scan another code", systemImage: "qrcode.viewfinder") { scans = true }
                Button("Unlink", systemImage: "xmark", role: .destructive) { unlinks = true }
            } label: {
                Image(systemName: "ellipsis").font(.headline).frame(width: 42, height: 42).background(Color(white: 0.11), in: .circle)
            }
            .accessibilityLabel("More")
        }
        .padding(.vertical, 10)
    }

    @ViewBuilder private var screenshot: some View {
        if !latest.allowed {
            Button { Task { await latest.ask() } } label: {
                HStack(spacing: 14) {
                    Image(systemName: "camera.viewfinder").font(.title2).frame(width: 44)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Show my latest screenshot").font(.subheadline.weight(.semibold))
                        Text("Then sending it is one tap. Needs access to Photos.").font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                }
                .padding(16).background(Color(white: 0.09), in: .rect(cornerRadius: 24))
            }
            .buttonStyle(Press())
        } else if let asset = latest.asset {
            HStack(spacing: 16) {
                Group {
                    if let picture = latest.picture { Image(uiImage: picture).resizable().scaledToFill() } else { Color(white: 0.16) }
                }
                .frame(width: 64, height: 110).clipShape(.rect(cornerRadius: 12))
                VStack(alignment: .leading, spacing: 4) {
                    Text("Latest screenshot").font(.headline)
                    if let date = asset.creationDate { Text(date, format: .relative(presentation: .named)).font(.subheadline).foregroundStyle(.secondary) }
                    Spacer(minLength: 6)
                    Button {
                        prepare { [latest] in try await latest.file().map { [$0] } ?? [] }
                    } label: {
                        Label("Send", systemImage: "arrow.up").font(.subheadline.bold()).foregroundStyle(.black)
                            .padding(.horizontal, 20).frame(height: 40).background(.white, in: .capsule)
                    }
                    .buttonStyle(Press()).disabled(preparing).opacity(preparing ? 0.6 : 1)
                }
                .padding(.vertical, 4)
                Spacer()
            }
            .padding(16).background(Color(white: 0.09), in: .rect(cornerRadius: 26))
        }
    }

    /// iOS' own button: with any other it would ask each time whether Madara may paste.
    private var copied: some View {
        HStack(spacing: 14) {
            Image(systemName: "doc.on.clipboard").font(.title3).frame(width: 30)
            VStack(alignment: .leading, spacing: 2) {
                Text("Send what you copied").font(.subheadline.weight(.semibold))
                Text("Links, text and pictures").font(.caption).foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
            PasteButton(supportedContentTypes: [.image, .movie, .url, .text, .data]) { things in
                Task { @MainActor in model.paste(things) }
            }
            .buttonBorderShape(.capsule).tint(Color(white: 0.24))
        }
        .padding(.horizontal, 18).padding(.vertical, 14).background(Color(white: 0.09), in: .rect(cornerRadius: 24))
    }

    private func big(_ text: String, _ symbol: String) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            Image(systemName: symbol).font(.title2).frame(height: 28)
            Text("Send \(text.lowercased())").font(.subheadline.weight(.semibold))
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(18).background(Color(white: 0.09), in: .rect(cornerRadius: 24))
    }

    private var empty: some View {
        VStack(spacing: 6) {
            Text("Nothing shared yet").font(.headline)
            Text("Drop a file, a link or text on Madara on your computer and it shows up here. In other apps, use Share and pick Madara.")
                .font(.subheadline).foregroundStyle(.secondary).multilineTextAlignment(.center)
        }
        .padding(.horizontal, 24).padding(.top, 36)
    }

    @ViewBuilder private func shelf(_ title: String, _ items: [Shared]) -> some View {
        if !items.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                Text(title).font(.footnote.weight(.semibold)).foregroundStyle(.secondary).padding(.leading, 6).padding(.bottom, 8)
                VStack(spacing: 0) {
                    ForEach(items) { item in Row(item: item) { shown = $0 } }
                }
                .background(Color(white: 0.09), in: .rect(cornerRadius: 24))
            }
            .padding(.top, 8)
        }
    }
}

private struct Row: View {
    @EnvironmentObject private var model: Model
    let item: Shared
    let show: (URL) -> Void
    @State private var saved = false
    @State private var copied = false

    var body: some View {
        let file = model.files[item.id]
        Button { item.isText ? copy() : model.fetch(item, then: show) } label: {
            HStack(spacing: 14) {
                Thumb(file: item.isText ? nil : file, symbol: item.isLink ? "link" : item.isText ? "text.alignleft" : Files.symbol(item.name))
                VStack(alignment: .leading, spacing: 2) {
                    Text(item.name).font(.subheadline.weight(.semibold)).lineLimit(1).truncationMode(.middle)
                    Text(about).font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
                if let part = model.fetching[item.id] {
                    Ring(part: part).scaleEffect(0.7)
                } else if item.isText {
                    Image(systemName: copied ? "checkmark" : "doc.on.doc").font(.body.weight(.semibold)).frame(width: 40, height: 40)
                } else if let file {
                    if Files.isPicture(item.name) {
                        Button(action: copy) { Image(systemName: copied ? "checkmark" : "doc.on.doc").font(.body.weight(.semibold)).frame(width: 40, height: 40) }
                            .accessibilityLabel("Copy \(item.name)")
                    }
                    ShareLink(item: file) { Image(systemName: "square.and.arrow.up").font(.body.weight(.semibold)).frame(width: 40, height: 40) }
                } else {
                    Image(systemName: "arrow.down.circle").font(.title3).foregroundStyle(.secondary).frame(width: 40, height: 40)
                }
            }
            .padding(.horizontal, 14).padding(.vertical, 10)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .contextMenu {
            if item.isText {
                Button("Copy", systemImage: "doc.on.doc") { copy() }
                if item.isLink { Button("Open link", systemImage: "safari") { read { text in if let url = URL(string: text) { UIApplication.shared.open(url) } } } }
            } else if let file {
                if Files.isPicture(item.name) { Button("Copy", systemImage: "doc.on.doc") { copy() } }
                if Files.isPicture(item.name) || Files.isVideo(item.name) {
                    Button("Save to Photos", systemImage: "square.and.arrow.down") { save(file) }
                }
                ShareLink(item: file)
            }
            Button("Remove", systemImage: "trash", role: .destructive) { model.remove(item) }
        }
    }

    private var about: String {
        if copied { return "Copied" }
        if saved { return "Saved to Photos" }
        if item.isText { return item.isLink ? "Link · Tap to copy" : "Text · Tap to copy" }
        return Int64(clamping: item.size).formatted(.byteCount(style: .file))
    }

    private func read(_ then: @escaping (String) -> Void) {
        model.fetch(item) { file in
            guard let text = try? String(contentsOf: file, encoding: .utf8) else { return model.trouble = "It can't be read." }
            then(item.isLink ? text.trimmingCharacters(in: .whitespacesAndNewlines) : text)
        }
    }

    /// Puts it on this phone's clipboard.
    private func copy() {
        if item.isText {
            read { text in
                UIPasteboard.general.string = text
                done()
            }
        } else {
            model.fetch(item) { file in
                guard let data = try? Data(contentsOf: file) else { return model.trouble = "It can't be read." }
                UIPasteboard.general.setData(data, forPasteboardType: (Files.type(item.name) ?? .image).identifier)
                done()
            }
        }
    }

    private func done() {
        UINotificationFeedbackGenerator().notificationOccurred(.success)
        copied = true
        Task {
            try? await Task.sleep(for: .seconds(2))
            copied = false
        }
    }

    private func save(_ file: URL) {
        Task {
            do {
                try await Files.saveToPhotos(file)
                saved = true
                try? await Task.sleep(for: .seconds(2))
                saved = false
            } catch { model.trouble = "It couldn't be saved. Allow Madara to add photos in the iPhone's settings." }
        }
    }
}

/// A small picture of a file, or what kind it is.
private struct Thumb: View {
    let file: URL?
    let symbol: String
    @State private var picture: UIImage?

    var body: some View {
        ZStack {
            Color(white: 0.17)
            if let picture { Image(uiImage: picture).resizable().scaledToFill() } else { Image(systemName: symbol).foregroundStyle(.secondary) }
        }
        .frame(width: 46, height: 46).clipShape(.rect(cornerRadius: 12))
        .task(id: file) {
            guard let file else { return }
            let request = QLThumbnailGenerator.Request(fileAt: file, size: CGSize(width: 46, height: 46), scale: 3, representationTypes: .thumbnail)
            picture = try? await QLThumbnailGenerator.shared.generateBestRepresentation(for: request).uiImage
        }
    }
}

struct Ring: View {
    var part: Double

    var body: some View {
        ZStack {
            Circle().stroke(.white.opacity(0.15), lineWidth: 4)
            Circle().trim(from: 0, to: max(part, 0.03)).stroke(.white, style: StrokeStyle(lineWidth: 4, lineCap: .round)).rotationEffect(.degrees(-90))
        }
        .frame(width: 34, height: 34)
        .animation(.easeOut(duration: 0.25), value: part)
    }
}

struct Press: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.scaleEffect(configuration.isPressed ? 0.96 : 1).animation(.spring(duration: 0.25), value: configuration.isPressed)
    }
}
