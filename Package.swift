// swift-tools-version: 6.0
// Muxview's Swift package: the agent core the iOS apps build on, and the
// agent screens (UIKit, iOS only). The Swift code lives under apple/, beside
// the Android code under android/. It links the Rust core, which
// apple/Scripts/build-ffi.sh builds into apple/MuxviewRust.xcframework, so
// the package is used from a checkout (a local package), not by its URL.

import PackageDescription

let package = Package(
    name: "Muxview",
    defaultLocalization: "en",
    platforms: [
        .iOS(.v17),
        .macOS(.v14),
    ],
    products: [
        .library(name: "MuxviewCore", targets: ["MuxviewCore"]),
        // Carries a copy of the core. An app that also links the core into a
        // framework of its own would hold it twice, so such an app builds
        // the screens' sources itself (XFiles does).
        .library(name: "MuxviewUI", targets: ["MuxviewUI"]),
    ],
    targets: [
        // The Rust core (ffi/), built by apple/Scripts/build-ffi.sh, and its
        // Swift bindings, written by ffi/generate.sh.
        .binaryTarget(name: "MuxviewRust", path: "apple/MuxviewRust.xcframework"),
        .target(
            name: "MuxviewFFI",
            dependencies: ["MuxviewRust"],
            path: "apple/Sources/MuxviewFFI",
            // Generated code that only hands values over: built for size it
            // is a third smaller, and a 20,000-line log opens 3% slower.
            swiftSettings: [.unsafeFlags(["-Osize"], .when(configuration: .release))]
        ),
        .target(
            name: "MuxviewCore",
            dependencies: ["MuxviewFFI"],
            path: "apple/Sources/MuxviewCore"
        ),
        // UIKit: its files are empty outside iOS, so `swift test` on a Mac
        // still builds the package. Its strings come from spec/l10n.
        .target(
            name: "MuxviewUI",
            dependencies: ["MuxviewCore"],
            path: "apple/Sources/MuxviewUI",
            resources: [.process("Resources")]
        ),
        .testTarget(
            name: "MuxviewCoreTests",
            dependencies: ["MuxviewCore"],
            path: "apple/Tests/MuxviewCoreTests",
            // The tests read these from the source tree (#filePath).
            exclude: ["Fixtures"]
        ),
    ]
)
