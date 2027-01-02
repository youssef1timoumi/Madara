import Foundation
#if canImport(CryptoKit)
import CryptoKit
#else
import Crypto
#endif

/// What's asked of the computer. src/link.rs has the other side.
struct Ask: Codable {
    var op: String
    var round = ""
    var name: String?
    var rev: UInt64?
    var wait: Int?
    var id: String?
    var at: UInt64?
    var size: UInt64?
    var text: Bool?
}

struct Says: Codable {
    var ok: Bool
    var round: String
    var again: Bool?
    var why: String?
    var name: String?
    var hosts: [String]?
    var rev: UInt64?
    var items: [Shared]?
    var size: UInt64?
    var got: UInt64?
    var done: Bool?
}

/// Everything goes over the network sealed with the code's key.
enum Sealed {
    static let asks = Data("madara 1 asks".utf8)
    static let says = Data("madara 1 says".utf8)

    /// The sealed bytes, which begin with what makes them one of a kind.
    static func seal(_ head: some Encodable, _ body: Data, key: Data, about: Data) throws -> Data {
        let head = try JSONEncoder().encode(head)
        var plain = Data()
        withUnsafeBytes(of: UInt32(head.count).bigEndian) { plain.append(contentsOf: $0) }
        plain.append(head)
        plain.append(body)
        return try ChaChaPoly.seal(plain, using: SymmetricKey(data: key), authenticating: about).combined
    }

    static func open<T: Decodable>(_ sealed: Data, key: Data, about: Data, as: T.Type = T.self) throws -> (T, Data) {
        let box = try ChaChaPoly.SealedBox(combined: sealed)
        let plain = Data(try ChaChaPoly.open(box, using: SymmetricKey(data: key), authenticating: about))
        guard plain.count >= 4 else { throw Trouble.nonsense }
        let long = plain.prefix(4).reduce(0) { $0 << 8 | Int($1) }
        guard plain.count - 4 >= long else { throw Trouble.nonsense }
        let head = plain.subdata(in: 4..<4 + long)
        return (try JSONDecoder().decode(T.self, from: head), plain.subdata(in: 4 + long..<plain.count))
    }
}
