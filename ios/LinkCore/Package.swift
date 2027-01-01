// swift-tools-version: 6.0
import PackageDescription

// Apple's systems have the same as CryptoKit. On a Mac it isn't even looked at, or xtool would want to
// pack a part of it that's never built there.
#if os(Linux)
let crypto: [Package.Dependency] = [.package(url: "https://github.com/apple/swift-crypto.git", from: "3.0.0")]
let uses: [Target.Dependency] = [.product(name: "Crypto", package: "swift-crypto", condition: .when(platforms: [.linux]))]
#else
let crypto: [Package.Dependency] = []
let uses: [Target.Dependency] = []
#endif

// The link with the computer, without anything of the iPhone's: it builds and tests on Linux.
let package = Package(
    name: "LinkCore",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [.library(name: "LinkCore", targets: ["LinkCore"])],
    dependencies: crypto,
    targets: [
        .target(name: "LinkCore", dependencies: uses),
        .testTarget(name: "LinkCoreTests", dependencies: ["LinkCore"]),
    ],
    swiftLanguageModes: [.v5]
)
