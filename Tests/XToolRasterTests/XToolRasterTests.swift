import Foundation
import Testing
import XToolRaster

struct XToolRasterTests {
    // Blue on the left half, transparent on the right.
    private let svg = Data("""
    <svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"><rect width="2" height="2" fill="blue"/></svg>
    """.utf8)
    private let pdf = Data("""
    %PDF-1.4
    1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj
    2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj
    3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 4 2]/Contents 4 0 R>>endobj
    4 0 obj<</Length 23>>stream
    0 0 1 rg 0 0 2 2 re f
    endstream endobj
    trailer<</Root 1 0 R>>
    %%EOF
    """.utf8)

    @Test func readsSizes() throws {
        #expect(try SVGRenderer.size(of: svg) == (4, 2))
        #expect(try PDFRenderer.pageSize(of: pdf) == (4, 2))
    }

    @Test func rendersBGRA() throws {
        let row: [UInt8] = [255, 0, 0, 255, 255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0]
        for image in [
            try SVGRenderer.render(svg, width: 4, height: 2),
            try PDFRenderer.render(pdf, width: 4, height: 2)
        ] {
            #expect(image.width == 4)
            #expect(image.height == 2)
            #expect(image.pixels == row + row)
        }
    }

    @Test func errorsCrossTheCBridge() {
        #expect(throws: RasterError.self) { try SVGRenderer.size(of: Data()) }
        #expect(throws: RasterError.self) { try SVGRenderer.render(Data("nope".utf8), width: 1, height: 1) }
        #expect(throws: RasterError.self) { try PDFRenderer.render(Data("nope".utf8), width: 1, height: 1) }
        #expect(throws: RasterError.self) { try SVGRenderer.render(svg, width: 0, height: 1) }
        #expect(throws: RasterError.self) { try SVGRenderer.render(svg, width: .max, height: .max) }
    }
}
