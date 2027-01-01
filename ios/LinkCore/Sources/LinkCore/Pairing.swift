import Foundation

/// What the QR code says: the key only the two know, and where the computer may be found.
public struct Pairing: Codable, Equatable, Sendable {
    public var key: Data
    public var port: Int
    public var hosts: [String]
    public var name: String

    /// Where Madara may listen when its port was taken. The same are in src/link.rs.
    static let ports = [41837, 35291, 28461, 21739]

    /// From `madara://pair/<key>/<port>/<host>/<host>`.
    public init?(_ text: String) {
        let start = "madara://pair/"
        guard text.lowercased().hasPrefix(start) else { return nil }
        let parts = text.dropFirst(start.count).split(separator: "/").map(String.init)
        guard parts.count >= 3, let key = Self.base32(parts[0]), key.count == 32,
              let port = Int(parts[1]), (1...65535).contains(port) else { return nil }
        let hosts = parts[2...].prefix(8).map { $0.lowercased() }.filter(Self.near)
        guard !hosts.isEmpty else { return nil }
        self.key = key
        self.port = port
        self.hosts = Array(hosts)
        name = "Your computer"
    }

    /// Only the home network and Tailscale's: a code from elsewhere can't send files away.
    static func near(_ host: String) -> Bool {
        if host.hasSuffix(".local") {
            return host.dropLast(6).allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-") } && host.count > 6
        }
        let parts = host.split(separator: ".", omittingEmptySubsequences: false).map { UInt8($0) }
        guard parts.count == 4, !parts.contains(nil), let a = parts[0], let b = parts[1] else { return false }
        switch a {
        case 10, 127: return true
        case 192: return b == 168
        case 172: return (16...31).contains(b)
        case 100: return (64...127).contains(b)
        default: return false
        }
    }

    static func base32(_ text: String) -> Data? {
        let letters = Array("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567")
        var out = Data()
        var bits: UInt32 = 0
        var count = 0
        for c in text.uppercased() {
            guard let value = letters.firstIndex(of: c) else { return nil }
            bits = (bits << 5 | UInt32(value)) & 0xFFFF
            count += 5
            if count >= 8 {
                count -= 8
                out.append(UInt8(truncatingIfNeeded: bits >> UInt32(count)))
            }
        }
        return out
    }
}
