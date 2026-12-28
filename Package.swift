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
            checksum: "3f9237e82e9cc45c842780f2234f409b95f5c5e534884659c1bbe37cf0f7cc08"
        ),
        .testTarget(name: "RCodesignTests", dependencies: ["RCodesign"])
    ]
)
