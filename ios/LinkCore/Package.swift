// swift-tools-version: 6.0
import PackageDescription

// The link with the computer, without anything of the iPhone's: it builds and tests on Linux.
let package = Package(
    name: "LinkCore",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [.library(name: "LinkCore", targets: ["LinkCore"])],
    dependencies: [.package(url: "https://github.com/apple/swift-crypto.git", from: "3.0.0")],
    targets: [
        // Apple's systems have the same as CryptoKit.
        .target(name: "LinkCore", dependencies: [
            .product(name: "Crypto", package: "swift-crypto", condition: .when(platforms: [.linux])),
        ]),
        .testTarget(name: "LinkCoreTests", dependencies: ["LinkCore"]),
    ],
    swiftLanguageModes: [.v5]
)
