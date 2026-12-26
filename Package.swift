// swift-tools-version: 6.2

import PackageDescription

let package = Package(
    name: "swift-rcodesign",
    platforms: [.macOS(.v11), .iOS(.v15)],
    products: [
        .library(name: "RCodesign", targets: ["RCodesign"])
    ],
    targets: [
        .target(
            name: "RCodesign",
            dependencies: ["RCodesignBinary"],
            linkerSettings: [
                .linkedFramework("Security", .when(platforms: [.macOS, .iOS])),
                .linkedFramework("CoreFoundation", .when(platforms: [.macOS, .iOS])),
                .linkedLibrary("iconv", .when(platforms: [.macOS, .iOS])),
                .linkedLibrary("dl", .when(platforms: [.linux])),
                .linkedLibrary("pthread", .when(platforms: [.linux])),
                .linkedLibrary("m", .when(platforms: [.linux])),
                .linkedLibrary("rt", .when(platforms: [.linux])),
                .linkedLibrary("util", .when(platforms: [.linux]))
            ]
        ),
        .binaryTarget(
            name: "RCodesignBinary",
            url: "https://github.com/devlisek/swift-rcodesign/releases/download/source-0.2.0+freebsd/RCodesignBinary.artifactbundle.zip",
            checksum: "c1dade5830d73545cbd186788f66c86d1594be0961257fda2239f2869a0e4c03"
        ),
        .testTarget(name: "RCodesignTests", dependencies: ["RCodesign"])
    ]
)
