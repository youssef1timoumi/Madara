import Foundation
import XCTest
@testable import LinkCore

final class LinkCoreTests: XCTestCase {
    func testReadsTheCode() throws {
        let code = "madara://pair/AAAQEAYEAUDAOCAJBIFQYDIOB4IBCEQTCQKRMFYYDENBWHA5DYPQ/41837/192.168.1.20/MY-PC.LOCAL"
        let pairing = try XCTUnwrap(Pairing(code))
        XCTAssertEqual(pairing.key, Data(0..<32))
        XCTAssertEqual(pairing.port, 41837)
        XCTAssertEqual(pairing.hosts, ["192.168.1.20", "my-pc.local"])
    }

    func testRefusesOtherCodes() {
        let key = "AAAQEAYEAUDAOCAJBIFQYDIOB4IBCEQTCQKRMFYYDENBWHA5DYPQ"
        for bad in ["https://example.com", "madara://pair/", "madara://pair/ABC/1/192.168.1.2", "madara://pair/\(key)/0/192.168.1.2",
                    "madara://pair/\(key)/41837/8.8.8.8", "madara://pair/\(key)/41837/evil.com", "madara://pair/\(key)/41837/a@b.local"] {
            XCTAssertNil(Pairing(bad), bad)
        }
    }

    func testOnlyNearHosts() {
        for host in ["10.0.0.1", "172.16.0.1", "100.64.0.1", "a-b.local"] { XCTAssertTrue(Pairing.near(host), host) }
        for host in ["172.32.0.1", "100.1.1.1", "1.2.3", "1.2.3.4.5", ".local", "192.168.1.1.evil.com", "192.168..1"] { XCTAssertFalse(Pairing.near(host), host) }
    }

    /// The same bytes are in the test of src/link.rs.
    func testSealedAsTheComputerDoes() throws {
        let sealed = Data(hex: "000102030405060708090a0b89fb080d5235ca3095b91d9ff16e7a41b400db8232111d5add5844b293d0410ce121e970fd65")
        let (ask, body) = try Sealed.open(sealed, key: Data(0..<32), about: Sealed.asks, as: [String: String].self)
        XCTAssertEqual(ask, ["op": "list"])
        XCTAssertEqual(body, Data("piece".utf8))
        XCTAssertThrowsError(try Sealed.open(sealed, key: Data(0..<32), about: Sealed.says, as: [String: String].self))
        let mine = try Sealed.seal(ask, body, key: Data(0..<32), about: Sealed.says)
        XCTAssertEqual(try Sealed.open(mine, key: Data(0..<32), about: Sealed.says, as: [String: String].self).1, body)
    }

    func testFindsTheGroup() {
        let profile = Data("junk<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>Entitlements</key><dict><key>com.apple.security.application-groups</key><array><string>group.a</string></array></dict></dict></plist>junk".utf8)
        XCTAssertEqual(Store.groups(in: profile), ["group.a"])
        XCTAssertEqual(Store.groups(in: Data("nothing".utf8)), [])
    }

    /// With a real Madara: MADARA_CODE is what its QR code says.
    func testLive() async throws {
        guard let code = ProcessInfo.processInfo.environment["MADARA_CODE"] else { throw XCTSkip("no MADARA_CODE") }
        let computer = Computer(try XCTUnwrap(Pairing(code)), phone: "Test phone")
        let pairing = try await computer.hello()
        XCTAssertNotEqual(pairing.name, "Your computer")
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let file = folder.appendingPathComponent("a")
        let data = Data((0..<5_300_000).map { UInt8(truncatingIfNeeded: $0 &* 31 ^ $0 >> 9) })
        try data.write(to: file)
        let start = Date()
        let before = try await computer.list()
        // It hears of it while it waits.
        async let heard = computer.list(after: before.rev)
        try await computer.send(file, as: "From the phone 🎉.bin")
        print("sent in", Date().timeIntervalSince(start))
        let news = try await heard
        XCTAssertGreaterThan(news.rev, before.rev)
        let listed = try await computer.list().items
        let item = try XCTUnwrap(listed.first { $0.name.hasPrefix("From the phone") })
        XCTAssertTrue(item.mine)
        let back = folder.appendingPathComponent("b")
        try await computer.fetch(item, to: back)
        XCTAssertEqual(try Data(contentsOf: back), data)
        // A text, which is known by how it begins.
        let copied = "https://example.com/é?a=b"
        try Data(copied.utf8).write(to: file)
        try await computer.send(file, as: "Text.txt", text: true)
        let text = try await computer.list().items[0]
        XCTAssertTrue(text.isLink && text.mine)
        XCTAssertEqual(text.name, copied)
        try await computer.fetch(text, to: back)
        XCTAssertEqual(try String(contentsOf: back, encoding: .utf8), copied)
        XCTAssertFalse(item.isText)
        // An empty one, too.
        try Data().write(to: file)
        try await computer.send(file, as: "empty.txt")
        for item in try await computer.list().items where item.mine { try await computer.remove(item.id) }
        let left = try await computer.list().items
        XCTAssertFalse(left.contains { $0.mine })
        // Another key is of no use.
        var other = pairing
        other.key = Data(repeating: 7, count: 32)
        do {
            _ = try await Computer(other, phone: "x").hello()
            XCTFail("it let a stranger in")
        } catch { XCTAssertEqual(error as? Trouble, .unlinked) }
        // Somewhere else, it's found at its other ports and addresses.
        var moved = pairing
        moved.port = 9
        moved.hosts = ["10.255.255.1"] + pairing.hosts
        let found = try await Computer(moved, phone: "Test phone").hello()
        XCTAssertEqual(found.port, pairing.port)
    }
}

extension Data {
    init(hex: String) {
        let all = Array(hex)
        self = Data(stride(from: 0, to: all.count - 1, by: 2).map { UInt8(String(all[$0...$0 + 1]), radix: 16) ?? 0 })
    }
}
