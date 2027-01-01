// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Madara",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [
        .library(name: "Madara", targets: ["Madara"]),
        // What's in the share sheet.
        .library(name: "MadaraShare", targets: ["MadaraShare"]),
    ],
    dependencies: [.package(path: "LinkCore")],
    targets: [
        .target(name: "Madara", dependencies: ["LinkCore"]),
        .target(name: "MadaraShare", dependencies: ["LinkCore"]),
    ],
    swiftLanguageModes: [.v5]
)
