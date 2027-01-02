import LinkCore
import SwiftUI
import UIKit

@MainActor
final class Model: ObservableObject {
    enum Link { case looking, here, away }

    /// A file on its way to the computer.
    struct Sending: Identifiable {
        let id: String
        let name: String
        var part = 0.0
    }

    @Published private(set) var pairing = Store.load()
    @Published private(set) var link = Link.looking
    @Published private(set) var items: [Shared] = []
    @Published private(set) var sending: [Sending] = []
    /// How much of a file came, by its id.
    @Published private(set) var fetching: [String: Double] = [:]
    /// Those that are on this phone.
    @Published private(set) var files: [String: URL] = [:]
    @Published var trouble: String?

    private var computer: Computer?
    private var listening: Task<Void, Never>?
    private var jobs: [String: Task<Void, Never>] = [:]
    private var isActive = false

    var linked: Bool { pairing != nil }

    init() {
        try? FileManager.default.removeItem(at: Files.outbox)
        connect()
    }

    private func connect() {
        computer = pairing.map { Computer($0, phone: UIDevice.current.name) }
    }

    // ---- The link ----

    func scanned(_ text: String) {
        guard let new = Pairing(text) else {
            trouble = "That's not a code from Madara. It's on the Phone page on your computer, when you press \"Show code\"."
            return
        }
        // The same computer again keeps what's here.
        if new.key != pairing?.key { forget() }
        keep(new)
        connect()
        listen()
        UINotificationFeedbackGenerator().notificationOccurred(.success)
    }

    func unlink() {
        forget()
        keep(nil)
        connect()
        listen()
    }

    private func forget() {
        jobs.values.forEach { $0.cancel() }
        (jobs, items, sending, fetching, files) = ([:], [], [], [:], [:])
        try? FileManager.default.removeItem(at: Files.inbox)
    }

    private func keep(_ new: Pairing?) {
        guard new != pairing else { return }
        pairing = new
        Store.save(new)
    }

    func active(_ on: Bool) {
        guard on != isActive else { return }
        isActive = on
        if on {
            listen()
        } else {
            listening?.cancel()
            listening = nil
            // Time to finish what's on its way, as much as iOS gives.
            if !jobs.isEmpty { Background.finish { [weak self] in self?.jobs.isEmpty ?? true } }
        }
    }

    func retry() {
        link = .looking
        listen()
    }

    /// Hears of changes as long as the app is open.
    private func listen() {
        listening?.cancel()
        guard isActive, let computer else { return }
        if link == .away { link = .looking }
        listening = Task { [weak self] in
            var rev: UInt64?
            while !Task.isCancelled {
                do {
                    if rev == nil {
                        let now = try await computer.hello()
                        guard !Task.isCancelled else { return }
                        self?.keep(now)
                    }
                    let news = try await computer.list(after: rev)
                    guard !Task.isCancelled else { return }
                    rev = news.rev
                    self?.show(news.items)
                } catch is CancellationError {
                    return
                } catch {
                    guard !Task.isCancelled else { return }
                    rev = nil
                    self?.link = .away
                    if error as? Trouble == .unlinked {
                        self?.trouble = error.localizedDescription
                        return
                    }
                    try? await Task.sleep(for: .seconds(4))
                }
            }
        }
    }

    private func show(_ new: [Shared]) {
        link = .here
        withAnimation(.spring(duration: 0.4)) { items = new }
        for item in new where files[item.id] == nil {
            let file = Files.inbox(item)
            if FileManager.default.fileExists(atPath: file.path) {
                files[item.id] = file
            } else if item.isText || !item.mine && Files.isPicture(item.name) && item.size < 20_000_000 {
                // Pictures come by themselves, to be seen here, and texts to be copied at once.
                fetch(item)
            }
        }
        Files.sweep(keeping: Set(new.map(\.id)))
        files = files.filter { f in new.contains { $0.id == f.key } }
    }

    // ---- Files ----

    /// Sends files, which are copies of the app's own, and removes those.
    func send(_ urls: [URL], text: Bool = false) {
        guard let computer else { return }
        for url in urls {
            let job = Sending(id: Computer.newID(), name: text ? "What you copied" : url.lastPathComponent)
            withAnimation { sending.append(job) }
            jobs[job.id] = Task {
                do {
                    try await computer.send(url, as: url.lastPathComponent, id: job.id, text: text) { part in
                        Task { @MainActor in self.sent(job.id, part) }
                    }
                    UINotificationFeedbackGenerator().notificationOccurred(.success)
                } catch is CancellationError {
                    try? await computer.remove(job.id)
                } catch { trouble = error.localizedDescription }
                try? FileManager.default.removeItem(at: url.deletingLastPathComponent())
                withAnimation { sending.removeAll { $0.id == job.id } }
                jobs[job.id] = nil
            }
        }
    }

    /// Sends what was copied here.
    func paste(_ things: [NSItemProvider]) {
        for thing in things {
            Task {
                do {
                    switch try await Copied.read(thing) {
                    case .text(let text): send([try Files.text(text)], text: true)
                    case .file(let url): send([url])
                    }
                } catch { trouble = error.localizedDescription }
            }
        }
    }

    private func sent(_ id: String, _ part: Double) {
        if let i = sending.firstIndex(where: { $0.id == id }) { sending[i].part = max(part, sending[i].part) }
    }

    func stop(_ id: String) { jobs[id]?.cancel() }

    func fetch(_ item: Shared, then: @escaping (URL) -> Void = { _ in }) {
        if let file = files[item.id] { return then(file) }
        guard let computer, jobs[item.id] == nil else { return }
        fetching[item.id] = 0
        jobs[item.id] = Task {
            do {
                let file = Files.inbox(item)
                try await computer.fetch(item, to: file) { part in
                    Task { @MainActor in if self.fetching[item.id] != nil { self.fetching[item.id] = part } }
                }
                files[item.id] = file
                then(file)
            } catch is CancellationError {
            } catch { trouble = error.localizedDescription }
            fetching[item.id] = nil
            jobs[item.id] = nil
        }
    }

    func remove(_ item: Shared) {
        guard let computer else { return }
        withAnimation { items.removeAll { $0.id == item.id } }
        Task {
            do { try await computer.remove(item.id) } catch { trouble = error.localizedDescription }
        }
    }
}

/// Lets a transfer go on a little after the app is left.
@MainActor
enum Background {
    static func finish(until done: @escaping @MainActor () -> Bool) {
        var id = UIBackgroundTaskIdentifier.invalid
        let end = {
            UIApplication.shared.endBackgroundTask(id)
            id = .invalid
        }
        id = UIApplication.shared.beginBackgroundTask { end() }
        Task {
            while !done(), id != .invalid { try? await Task.sleep(for: .milliseconds(300)) }
            if id != .invalid { end() }
        }
    }
}
