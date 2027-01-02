import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// A file on the shelf both share.
public struct Shared: Codable, Identifiable, Equatable, Sendable {
    public var id: String
    public var name: String
    public var size: UInt64
    /// This phone sent it.
    public var mine: Bool
    /// It's what was copied, to be copied again here. Its name is how it begins.
    public var text: Bool?

    public var isText: Bool { text == true }
    public var isLink: Bool { isText && Self.isLink(name) }

    public static func isLink(_ text: String) -> Bool {
        let start = text.lowercased()
        return (start.hasPrefix("http://") || start.hasPrefix("https://")) && !text.contains(where: \.isWhitespace)
    }
}

public enum Trouble: LocalizedError, Equatable {
    case away, unlinked, nonsense
    case said(String)

    public var errorDescription: String? {
        switch self {
        case .away: "Can't reach your computer. It has to be on, with Madara running, on the same Wi-Fi or Tailscale."
        case .unlinked: "Your computer doesn't know this iPhone any more. Scan its code again."
        case .nonsense: "Your computer answered something strange."
        case .said(let why): why.prefix(1).uppercased() + why.dropFirst() + "."
        }
    }
}

/// The linked computer.
public actor Computer {
    public private(set) var pairing: Pairing
    private let phone: String
    private var round = ""
    private var place: URL?
    private let session: URLSession
    /// For looking where it is: most places won't answer.
    private let quick: URLSession
    static let piece = 1 << 20

    public init(_ pairing: Pairing, phone: String) {
        self.pairing = pairing
        self.phone = phone
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 40
        config.httpMaximumConnectionsPerHost = 6
        session = URLSession(configuration: config)
        config.timeoutIntervalForRequest = 4
        config.timeoutIntervalForResource = 5
        quick = URLSession(configuration: config)
    }

    // ---- What can be asked ----

    /// Says hello: the pairing as it is now, for it may have moved.
    public func hello() async throws -> Pairing {
        place = nil
        try await find()
        return pairing
    }

    /// What's on the shelf. With a `rev` it waits until that's old, or some seconds are over.
    public func list(after rev: UInt64? = nil) async throws -> (rev: UInt64, items: [Shared]) {
        let (says, _) = try await ask(Ask(op: "list", rev: rev, wait: rev == nil ? 0 : 20))
        return (says.rev ?? 0, says.items ?? [])
    }

    public func remove(_ id: String) async throws {
        _ = try await ask(Ask(op: "drop", id: id))
    }

    public static func newID() -> String {
        UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
    }

    /// Sends a file, and goes on where it was when the network comes and goes.
    /// A `text` is for the computer to copy, and not a file to it.
    public func send(_ file: URL, as name: String, id: String = newID(), text: Bool = false, progress: @Sendable (Double) -> Void = { _ in }) async throws {
        let handle = try FileHandle(forReadingFrom: file)
        defer { try? handle.close() }
        let size = try handle.seekToEnd()
        var at: UInt64 = 0
        var failures = 0
        while true {
            try Task.checkCancellation()
            try handle.seek(toOffset: at)
            let body = try handle.read(upToCount: Self.piece) ?? Data()
            do {
                let (says, _) = try await ask(Ask(op: "put", name: name, id: id, at: at, size: size, text: text ? true : nil), body)
                if says.done == true { break }
                guard let got = says.got, got <= size else { throw Trouble.nonsense }
                // No further is a failure too, or it could go on forever.
                failures = got > at ? 0 : failures + 1
                if failures > 4 { throw Trouble.nonsense }
                at = got
                progress(Double(at) / Double(max(size, 1)))
            } catch Trouble.away where failures < 4 {
                failures += 1
                try await Task.sleep(for: .seconds(failures))
            }
        }
        progress(1)
    }

    /// Fetches a file to a place of the phone's.
    public func fetch(_ item: Shared, to file: URL, progress: @Sendable (Double) -> Void = { _ in }) async throws {
        let part = file.appendingPathExtension("part")
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        guard FileManager.default.createFile(atPath: part.path, contents: nil) else { throw Trouble.said("no room on this iPhone") }
        var whole = false
        defer { if !whole { try? FileManager.default.removeItem(at: part) } }
        let handle = try FileHandle(forWritingTo: part)
        defer { try? handle.close() }
        var at: UInt64 = 0
        var failures = 0
        while true {
            try Task.checkCancellation()
            do {
                let (says, body) = try await ask(Ask(op: "get", id: item.id, at: at))
                guard let size = says.size else { throw Trouble.nonsense }
                try handle.write(contentsOf: body)
                at += UInt64(body.count)
                failures = 0
                progress(Double(at) / Double(max(size, 1)))
                if at >= size { break }
                if body.isEmpty { throw Trouble.nonsense }
            } catch Trouble.away where failures < 4 {
                failures += 1
                try await Task.sleep(for: .seconds(failures))
            }
        }
        try handle.synchronize()
        try? FileManager.default.removeItem(at: file)
        try FileManager.default.moveItem(at: part, to: file)
        whole = true
    }

    // ---- How it's asked ----

    private func ask(_ ask: Ask, _ body: Data = Data()) async throws -> (Says, Data) {
        for tried in 0..<2 {
            if place == nil { try await find() }
            guard let here = place else { throw Trouble.away }
            do {
                return try await post(ask, body, to: here, with: session)
            } catch Trouble.away where tried == 0 {
                // It may have got another address.
                if place == here { place = nil }
            }
        }
        throw Trouble.away
    }

    private func post(_ ask: Ask, _ body: Data, to: URL, with session: URLSession) async throws -> (Says, Data) {
        var ask = ask
        for _ in 0..<4 {
            ask.round = round
            let sealed = try Sealed.seal(ask, body, key: pairing.key, about: Sealed.asks)
            var request = URLRequest(url: to, timeoutInterval: session.configuration.timeoutIntervalForRequest)
            request.httpMethod = "POST"
            request.setValue("application/octet-stream", forHTTPHeaderField: "Content-Type")
            let answer: Data, response: URLResponse
            do {
                (answer, response) = try await session.upload(for: request, from: sealed)
            } catch {
                if Task.isCancelled || (error as? URLError)?.code == .cancelled { throw CancellationError() }
                throw Trouble.away
            }
            guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw Trouble.unlinked }
            // Only the computer could say this, and only to what was just asked.
            guard let (says, out) = try? Sealed.open(answer, key: pairing.key, about: Sealed.says + sealed.prefix(12), as: Says.self) else { throw Trouble.nonsense }
            round = says.round
            if says.again == true { continue }
            guard says.ok else { throw Trouble.said(says.why ?? "it didn't work") }
            return (says, out)
        }
        throw Trouble.away
    }

    /// Looks everywhere it may be at once: the first that answers with the key is it.
    private func find() async throws {
        let usual = pairing.hosts.compactMap { Self.url($0, pairing.port) }
        let others = pairing.hosts.flatMap { h in Pairing.ports.filter { $0 != pairing.port }.compactMap { Self.url(h, $0) } }
        var refused = false
        for urls in [usual, others] {
            let found = await withTaskGroup(of: (URL, Result<Says, Error>).self) { group in
                for url in urls {
                    group.addTask {
                        do { return (url, .success(try await self.post(Ask(op: "hello", name: self.phone), Data(), to: url, with: self.quick).0)) } catch { return (url, .failure(error)) }
                    }
                }
                for await (url, result) in group {
                    switch result {
                    case .success(let says):
                        group.cancelAll()
                        return (url, says) as (URL, Says)?
                    case .failure(let error):
                        if (error as? Trouble) == .unlinked { refused = true }
                    }
                }
                return nil
            }
            if let (url, says) = found {
                place = url
                pairing.port = url.port ?? pairing.port
                pairing.name = says.name ?? pairing.name
                // Where it can be found now, and where it was: that may be its address at home.
                let now = (says.hosts ?? []).filter(Pairing.near)
                pairing.hosts = Array((now + pairing.hosts.filter { !now.contains($0) }).prefix(8))
                return
            }
            try Task.checkCancellation()
            // It's there, and doesn't know the key.
            if refused { throw Trouble.unlinked }
        }
        throw Trouble.away
    }

    private static func url(_ host: String, _ port: Int) -> URL? {
        URL(string: "http://\(host):\(port)/v1")
    }
}
