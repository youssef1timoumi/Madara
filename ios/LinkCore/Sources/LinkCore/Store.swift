import Foundation

/// Where the app keeps the link, so that the one in the share sheet finds it too.
public enum Store {
    /// The folder both have. Whoever signs the app may have to rename its group, so its
    /// real name is read from what it was signed with.
    public static let folder: URL = {
        let files = FileManager.default
        #if os(iOS)
        for group in groups() {
            if let shared = files.containerURL(forSecurityApplicationGroupIdentifier: group) { return shared }
        }
        #endif
        return files.urls(for: .applicationSupportDirectory, in: .userDomainMask).first ?? files.temporaryDirectory
    }()

    private static var file: URL { folder.appendingPathComponent("link.json") }

    public static func load() -> Pairing? {
        try? JSONDecoder().decode(Pairing.self, from: Data(contentsOf: file))
    }

    public static func save(_ pairing: Pairing?) {
        guard let pairing, let data = try? JSONEncoder().encode(pairing) else {
            try? FileManager.default.removeItem(at: file)
            return
        }
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        #if os(iOS)
        try? data.write(to: file, options: [.atomic, .completeFileProtection])
        // The key stays on this phone.
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        var file = file
        try? file.setResourceValues(values)
        #else
        try? data.write(to: file, options: .atomic)
        #endif
    }

    #if os(iOS)
    private static func groups() -> [String] {
        let usual = "group.com.youssef1timoumi.madara"
        guard let url = Bundle.main.url(forResource: "embedded", withExtension: "mobileprovision"), let data = try? Data(contentsOf: url) else { return [usual] }
        return groups(in: data) + [usual]
    }
    #endif

    /// The groups in a provisioning profile, which has a property list inside.
    static func groups(in profile: Data) -> [String] {
        guard let start = profile.range(of: Data("<?xml".utf8)), let end = profile.range(of: Data("</plist>".utf8), in: start.lowerBound..<profile.endIndex),
              let all = try? PropertyListSerialization.propertyList(from: profile[start.lowerBound..<end.upperBound], format: nil) as? [String: Any],
              let rights = all["Entitlements"] as? [String: Any] else { return [] }
        return rights["com.apple.security.application-groups"] as? [String] ?? []
    }
}
