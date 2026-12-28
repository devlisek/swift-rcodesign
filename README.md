# xtool-rs-libs

Swift bindings to the Rust libraries used by [xtool](https://github.com/xtool-org/xtool):

| Product | Purpose | Built on |
| --- | --- | --- |
| `RCodesign` | Code signing | [apple-codesign](https://github.com/indygreg/apple-platform-rs/tree/main/apple-codesign) |
| `XToolRaster` | SVG and PDF rasterization | [resvg](https://github.com/linebender/resvg), [hayro](https://github.com/LaurenzV/hayro) |

WARNING: VERY VIBE CODED

The Rust crate builds one static library containing every module and its Rust
dependencies. They can't be split up: each Rust static library embeds its own
copy of the standard library, so linking two into one binary can fail with
duplicate symbols. Linkers with dead stripping enabled, the default for SwiftPM
release builds, drop the modules that you don't use.

Like [xadi](https://github.com/xtool-org/xadi), `scripts/build.sh` packages the
library in a SwiftPM static-library artifact bundle. Consumers of a published
package need Swift 6.2+, but do not need Rust. Supported platforms are macOS 11+
and glibc Linux on arm64 and x86_64, iOS 15+ on arm64 devices, and the iOS
Simulator on arm64 and x86_64.

## RCodesign

```swift
import Foundation
import RCodesign

let xml = Data("<plist><dict><key>get-task-allow</key><true/></dict></plist>".utf8)
try RCodesign.sign(
    at: URL(fileURLWithPath: "/path/to/App.app"),
    identity: .adHoc,
    options: .init(entitlements: ["": xml])
)

let certificate = try Data(contentsOf: URL(fileURLWithPath: "/path/to/certificate.der"))
let privateKey = try Data(contentsOf: URL(fileURLWithPath: "/path/to/private-key.pem"))
try RCodesign.sign(
    at: URL(fileURLWithPath: "/path/to/App.app"),
    identity: .certificate(certificateDER: certificate, privateKeyPEM: privateKey),
    options: .init(entitlements: ["": xml, "PlugIns/Widget.appex": xml])
)
```

The API provides ad-hoc and certificate-backed signing with XML or binary
entitlements dictionaries. Private keys must be a single unencrypted PKCS#1 RSA
or PKCS#8 PEM block and must match the DER certificate. Apple CA certificates and
team IDs are derived by apple-codesign; no timestamp server is contacted.
Embedded provisioning profiles are preserved. apple-codesign generates embedded
DER entitlements internally when signing.

Signing is recursive by default. Entitlements are keyed by bundle-relative path:
use `""` for the root and separate entries for extensions. Each bundle should
receive its own provisioned entitlements; the example reuses `xml` only for
brevity. Paths must exist and have no empty, `.` or `..` components. Set
`shallow: true` for a single bundle; this rejects nested entitlement entries.

It deliberately exposes upstream signing behavior rather than implementing
Apple's codesign command-line syntax:
existing metadata is imported automatically, bundle identifiers come from the
Info.plist, and shallow mode skips nested bundles but may sign embedded standalone
Mach-O files. In-place signing can leave partial changes on failure. A separate
output URL can be supplied to preserve the input.

Read a bundle or Mach-O executable's entitlements with:

```swift
let entitlements: Data? = try RCodesign.entitlements(at: appURL)
```

The result is an XML plist dictionary, or `nil` when the executable is unsigned
or has no entitlements. An empty dictionary remains a non-nil plist. Universal
binaries use the first architecture in file order. XML entitlements take precedence;
XML bytes are preserved, and DER is decoded when XML is absent. Reading does not verify the signature or trust,
and malformed inputs throw rather than being treated as absent entitlements.

Selective metadata preservation is not exposed yet.

## XToolRaster

```swift
import XToolRaster

let size = try SVGRenderer.size(of: svg)
let image = try SVGRenderer.render(svg, width: Int(size.width) * 2, height: Int(size.height) * 2)
image.pixels // premultiplied BGRA

let page = try PDFRenderer.pageSize(of: pdf)
let icon = try PDFRenderer.render(pdf, width: Int(page.width) * 2, height: Int(page.height) * 2)
```

Images are rendered in sRGB on a transparent background. Only the first page of a
PDF is rendered.

Text in SVGs uses the fonts installed on the machine, and falls back to
another if the requested font is missing. PDFs have to embed their fonts. Text without
a usable font is an error, rather than being left out. SVGs can embed images as data
URLs, but can't refer to other files.

## C ABI

The headers in `include` document the C ABI and allocation contracts. The Swift
wrappers free Rust error allocations and throw owned errors. Rust unwinding
panics are caught before returning through C. The ABI is experimental until
version 1.0.

## Development

Install Rust with rustup and Swift 6.2+. `make lint` also requires SwiftLint. The toolchain is pinned in
`rust-toolchain.toml`; `Cargo.lock` pins the dependency graph. On macOS, install
the macOS, iOS, and iOS Simulator targets once:

```sh
rustup target add --toolchain 1.95.0 $(./scripts/build.sh --list-targets)
make test
make lint
```

On macOS, builds require Xcode with the iOS SDKs and produce all five Apple
slices. Linux builds the native glibc architecture and requires a C compiler and
linker.
For faster local iteration on Apple Silicon:

```sh
RUST_TARGETS=aarch64-apple-darwin CARGO_PROFILE=dev make test
```

Build the artifact bundle with `make build` before invoking SwiftPM from a source
checkout. `make test-without-building` tests an existing bundle. Generated
artifacts are ignored by Git.

Set `XTL_SYSTEM_LIBRARIES=1` to link a `libxtool_rs` you built yourself instead
of the artifact bundle. SwiftPM finds it with pkg-config as `xtool_rs`, whose
`Cflags` must point to the directory with the headers from `include`.

## Releases

As in xadi, `./scripts/release.sh <major|minor|patch|v1.2.3>` pushes a `source-*` tag.
CI builds all seven platform variants, runs tests on macOS and Linux, uploads an
artifact bundle to the source tag's GitHub release, and publishes a `release`
branch and `v*` tag whose
manifest references that download. The remote GitHub repository must be configured
before releasing. No artifacts need to be committed to the source branch.
