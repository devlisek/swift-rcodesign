// swift-tools-version: 6.2

import PackageDescription

// The libraries that the Rust archive needs from the system. The whole archive
// is a single object file, so these apply no matter which part of it is used.
let systemLibraries: [LinkerSetting] = [
    .linkedFramework("Security", .when(platforms: [.macOS, .iOS])),
    .linkedFramework("CoreFoundation", .when(platforms: [.macOS, .iOS])),
    .linkedLibrary("iconv", .when(platforms: [.macOS, .iOS])),
    .linkedLibrary("dl", .when(platforms: [.linux])),
    .linkedLibrary("pthread", .when(platforms: [.linux])),
    .linkedLibrary("m", .when(platforms: [.linux])),
    .linkedLibrary("rt", .when(platforms: [.linux])),
    .linkedLibrary("util", .when(platforms: [.linux]))
]

let useSystemLibrary = Context.environment["XTL_SYSTEM_LIBRARIES"] == "1"

let binaryTarget: Target = if useSystemLibrary {
    .systemLibrary(
        name: "XToolRSBinary",
        path: "SystemLibrary",
        pkgConfig: "xtool_rs"
    )
} else {
    .binaryTarget(
        name: "XToolRSBinary",
        url: "https://github.com/devlisek/swift-rcodesign/releases/download/source-0.3.0+freebsd/XToolRSBinary.artifactbundle.zip",
        checksum: "2b807db2453d8a8aaca32f5418063132f64324c50ab583d05346bb0c706bd43d"
    )
}

let package = Package(
    name: "xtool-rs-libs",
    platforms: [.macOS(.v11), .iOS(.v15)],
    products: [
        .library(name: "RCodesign", targets: ["RCodesign"]),
        .library(name: "XToolRaster", targets: ["XToolRaster"])
    ],
    targets: [
        .target(
            name: "RCodesign",
            dependencies: ["XToolRSBinary"],
            linkerSettings: systemLibraries
        ),
        .target(
            name: "XToolRaster",
            dependencies: ["XToolRSBinary"],
            linkerSettings: systemLibraries
        ),
        binaryTarget,
        .testTarget(name: "RCodesignTests", dependencies: ["RCodesign"]),
        .testTarget(name: "XToolRasterTests", dependencies: ["XToolRaster"])
    ]
)
