import Foundation
import XToolRSBinary

/// Pixels in the format used by asset catalogs.
public struct RasterImage: Sendable {
    public let width: Int
    public let height: Int
    /// Premultiplied BGRA in sRGB, from top to bottom without row padding.
    public let pixels: [UInt8]
}

public enum SVGRenderer {
    /// The intrinsic size in CSS pixels. Physical units are resolved at 96 DPI.
    public static func size(of svg: Data) throws -> (width: Double, height: Double) {
        try measure(svg, with: xtrs_svg_size)
    }

    /// Renders an SVG onto a transparent background, stretching it to the given pixel size.
    ///
    /// Text uses the fonts installed on this machine, substituting any that are
    /// missing. Images have to be embedded as data URLs; other references are ignored.
    public static func render(_ svg: Data, width: Int, height: Int) throws -> RasterImage {
        try rasterize(svg, width: width, height: height, with: xtrs_svg_render)
    }
}

public enum PDFRenderer {
    /// The size of the first page in points.
    public static func pageSize(of pdf: Data) throws -> (width: Double, height: Double) {
        try measure(pdf, with: xtrs_pdf_page_size)
    }

    /// Renders the first page onto a transparent background, stretching it to the given pixel size.
    ///
    /// Throws if the page uses fonts that aren't embedded.
    public static func render(_ pdf: Data, width: Int, height: Int) throws -> RasterImage {
        try rasterize(pdf, width: width, height: height, with: xtrs_pdf_render)
    }
}

public struct RasterError: Swift.Error, Sendable, LocalizedError, CustomStringConvertible {
    public let description: String
    public var errorDescription: String? { description }

    init(_ description: String) {
        self.description = description
    }
}

private typealias ErrorPointer = UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>

private func measure(
    _ data: Data,
    with function: (
        UnsafePointer<UInt8>?, Int, UnsafeMutablePointer<Double>?, UnsafeMutablePointer<Double>?, ErrorPointer?
    ) -> Int32
) throws -> (width: Double, height: Double) {
    var width = 0.0
    var height = 0.0
    try data.withUnsafeBytes { data in
        try check { function(data.bytes, data.count, &width, &height, $0) }
    }
    return (width, height)
}

private func rasterize(
    _ data: Data, width: Int, height: Int,
    with function: (
        UnsafePointer<UInt8>?, Int, UInt32, UInt32, UnsafeMutablePointer<UInt8>?, Int, ErrorPointer?
    ) -> Int32
) throws -> RasterImage {
    // The renderers' limit. Checking it first avoids allocating absurd buffers.
    let limit = Int(UInt16.max)
    guard (1...limit).contains(width), (1...limit).contains(height) else {
        throw RasterError("Invalid image size \(width)x\(height)")
    }
    var pixels = [UInt8](repeating: 0, count: width * height * 4)
    try data.withUnsafeBytes { data in
        try pixels.withUnsafeMutableBufferPointer { output in
            try check {
                function(data.bytes, data.count, UInt32(width), UInt32(height), output.baseAddress, output.count, $0)
            }
        }
    }
    return RasterImage(width: width, height: height, pixels: pixels)
}

private func check(_ operation: (ErrorPointer) -> Int32) throws {
    var error: UnsafeMutablePointer<CChar>?
    defer { xtrs_error_free(error) }
    guard operation(&error) == 0 else {
        throw RasterError(error.map { String(cString: $0) } ?? "unknown error")
    }
}

private extension UnsafeRawBufferPointer {
    var bytes: UnsafePointer<UInt8>? { baseAddress?.assumingMemoryBound(to: UInt8.self) }
}
