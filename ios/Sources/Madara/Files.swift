import CoreTransferable
import LinkCore
import Photos
import SwiftUI
import UniformTypeIdentifiers

/// The app's copies of files, in and out.
enum Files {
    static let outbox = FileManager.default.temporaryDirectory.appendingPathComponent("out")
    static let inbox = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("in")

    /// Where a file from the computer goes: each in a folder of its own, for its name.
    static func inbox(_ item: Shared) -> URL {
        let name = item.name.replacingOccurrences(of: "/", with: "_")
        return inbox.appendingPathComponent(item.id.filter(\.isHexDigit)).appendingPathComponent(name.hasPrefix(".") ? "_" + name : name)
    }

    /// A place for a file that's about to be sent.
    static func outgoing(_ name: String) throws -> URL {
        let folder = outbox.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder.appendingPathComponent(name.replacingOccurrences(of: "/", with: "_"))
    }

    static func copy(_ url: URL) throws -> URL {
        let to = try outgoing(url.lastPathComponent)
        try FileManager.default.copyItem(at: url, to: to)
        return to
    }

    /// Files that left the shelf leave the phone, too.
    static func sweep(keeping ids: Set<String>) {
        for folder in (try? FileManager.default.contentsOfDirectory(at: inbox, includingPropertiesForKeys: nil)) ?? [] where !ids.contains(folder.lastPathComponent) {
            try? FileManager.default.removeItem(at: folder)
        }
    }

    static func type(_ name: String) -> UTType? { UTType(filenameExtension: (name as NSString).pathExtension) }
    static func isPicture(_ name: String) -> Bool { type(name)?.conforms(to: .image) ?? false }
    static func isVideo(_ name: String) -> Bool { type(name)?.conforms(to: .movie) ?? false }

    static func symbol(_ name: String) -> String {
        guard let type = type(name) else { return "doc" }
        if type.conforms(to: .image) { return "photo" }
        if type.conforms(to: .movie) { return "film" }
        if type.conforms(to: .audio) { return "music.note" }
        if type.conforms(to: .archive) { return "doc.zipper" }
        if type.conforms(to: .pdf) { return "doc.richtext" }
        return type.conforms(to: .text) ? "doc.text" : "doc"
    }

    /// Saves a picture or video with the others.
    static func saveToPhotos(_ url: URL) async throws {
        try await PHPhotoLibrary.shared().performChanges {
            let new = PHAssetCreationRequest.forAsset()
            new.addResource(with: isVideo(url.lastPathComponent) ? .video : .photo, fileURL: url, options: nil)
        }
    }
}

/// Something picked in Photos, as a file with its name.
struct Picked: Transferable {
    let url: URL

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(importedContentType: .item) { Picked(url: try Files.copy($0.file)) }
    }
}

/// The newest screenshot, so that sending it is one tap.
@MainActor
final class Latest: ObservableObject {
    @Published private(set) var asset: PHAsset?
    @Published private(set) var picture: UIImage?
    @Published private(set) var allowed = Latest.access

    private static var access: Bool {
        [.authorized, .limited].contains(PHPhotoLibrary.authorizationStatus(for: .readWrite))
    }

    func ask() async {
        let status = await PHPhotoLibrary.requestAuthorization(for: .readWrite)
        allowed = Self.access
        if status == .denied, let settings = URL(string: UIApplication.openSettingsURLString) { await UIApplication.shared.open(settings) }
        look()
    }

    func look() {
        allowed = Self.access
        guard allowed else { return }
        let options = PHFetchOptions()
        options.sortDescriptors = [NSSortDescriptor(key: "creationDate", ascending: false)]
        options.predicate = NSPredicate(format: "(mediaSubtypes & %d) != 0", PHAssetMediaSubtype.photoScreenshot.rawValue)
        options.fetchLimit = 1
        let newest = PHAsset.fetchAssets(with: .image, options: options).firstObject
        guard newest?.localIdentifier != asset?.localIdentifier else { return }
        (asset, picture) = (newest, nil)
        guard let newest else { return }
        let how = PHImageRequestOptions()
        how.isNetworkAccessAllowed = true
        how.deliveryMode = .highQualityFormat
        PHImageManager.default().requestImage(for: newest, targetSize: CGSize(width: 300, height: 600), contentMode: .aspectFit, options: how) { image, _ in
            Task { @MainActor in if self.asset?.localIdentifier == newest.localIdentifier { self.picture = image } }
        }
    }

    func file() async throws -> URL? {
        guard let asset else { return nil }
        let all = PHAssetResource.assetResources(for: asset)
        guard let photo = all.first(where: { $0.type == .fullSizePhoto }) ?? all.first(where: { $0.type == .photo }) else { return nil }
        // An edited one is called "FullSizeRender": the name it began with says more.
        let name = (all.first { $0.type == .photo } ?? photo).originalFilename
        let ending = (photo.originalFilename as NSString).pathExtension
        let to = try Files.outgoing((name as NSString).deletingPathExtension + (ending.isEmpty ? "" : "." + ending))
        let options = PHAssetResourceRequestOptions()
        options.isNetworkAccessAllowed = true
        try await PHAssetResourceManager.default().writeData(for: photo, toFile: to, options: options)
        return to
    }
}
