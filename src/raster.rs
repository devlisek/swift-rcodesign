//! SVG and PDF rasterization, using resvg and hayro.
//!
//! Output is premultiplied BGRA in sRGB, which is what Apple's asset catalogs
//! store. Content that can't be drawn is an error rather than being left out.

use crate::ffi::{Result, boundary, buffer, free_error};
use hayro::{
    RenderCache, RenderSettings,
    hayro_interpret::{InterpreterSettings, InterpreterWarning, util::TransformExt},
    hayro_syntax::{Pdf, page::Page},
    kurbo::Affine,
    render_into,
    vello_cpu::{
        Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit,
        color::palette::css::TRANSPARENT,
    },
};
use resvg::{
    tiny_skia,
    usvg::{
        self, Font, FontData, FontKey, FontResolver, FontdbResolver, ImageHrefResolver, Resolvers,
        fontdb::Database,
    },
};
use std::{
    ffi::c_char,
    slice,
    sync::{Arc, LazyLock, Mutex},
};

// MARK: SVG

/// The installed fonts, scanned the first time an SVG has text.
static SYSTEM_FONTS: LazyLock<FontdbResolver> = LazyLock::new(|| {
    FontdbResolver::new(|| {
        let mut db = Database::new();
        db.load_system_fonts();
        set_generic_families(&mut db);
        db
    })
});

/// Points the generic families at fonts that are installed.
///
/// fontdb hardcodes them to Microsoft's fonts. Serif is also what usvg falls
/// back to if a named font is missing, so without this any text whose font isn't
/// installed would disappear on a typical Linux machine.
fn set_generic_families(db: &mut Database) {
    let pick = |names: &[&str]| -> Option<String> {
        let installed = |name: &str| {
            db.faces()
                .any(|face| face.families.iter().any(|(family, _)| family == name))
        };
        names
            .iter()
            .find(|name| installed(name))
            .map(|name| name.to_string())
            .or_else(|| Some(db.faces().next()?.families.first()?.0.clone()))
    };
    let serif = pick(&[
        "Times New Roman",
        "Liberation Serif",
        "Tinos",
        "Nimbus Roman",
        "Noto Serif",
        "DejaVu Serif",
        "FreeSerif",
        // Prefer a mismatched text face over an arbitrary, maybe symbolic, one.
        "Liberation Sans",
        "Noto Sans",
        "DejaVu Sans",
    ]);
    let sans_serif = pick(&[
        "Arial",
        "Helvetica",
        "Liberation Sans",
        "Arimo",
        "Nimbus Sans",
        "Noto Sans",
        "DejaVu Sans",
        "FreeSans",
    ]);
    let monospace = pick(&[
        "Courier New",
        "Liberation Mono",
        "Cousine",
        "Nimbus Mono PS",
        "Noto Sans Mono",
        "DejaVu Sans Mono",
        "FreeMono",
        "DejaVu Sans",
    ]);
    if let Some(family) = serif {
        db.set_serif_family(family);
    }
    if let Some(family) = sans_serif {
        // Few systems have a real cursive or fantasy font.
        db.set_cursive_family(family.clone());
        db.set_fantasy_family(family.clone());
        db.set_sans_serif_family(family);
    }
    if let Some(family) = monospace {
        db.set_monospace_family(family);
    }
}

/// Records fonts that couldn't be found, since usvg skips their text.
struct RecordingFonts<'a> {
    fonts: &'a dyn FontResolver,
    missing: Mutex<Option<String>>,
}

impl FontResolver for RecordingFonts<'_> {
    fn select_font(&self, font: &Font) -> Option<FontKey> {
        let key = self.fonts.select_font(font);
        if key.is_none() {
            let families: Vec<_> = font.families().iter().map(|f| f.to_string()).collect();
            *self.missing.lock().unwrap() = Some(families.join(", "));
        }
        key
    }

    fn select_fallback(&self, c: char, font: &Font, used: &[FontKey]) -> Option<FontKey> {
        self.fonts.select_fallback(c, font, used)
    }

    fn load(&self, key: FontKey) -> Option<FontData> {
        self.fonts.load(key)
    }
}

fn parse_svg(data: &[u8], fonts: &dyn FontResolver) -> Result<usvg::Tree> {
    let fonts = RecordingFonts {
        fonts,
        missing: Mutex::new(None),
    };
    let resolvers = Resolvers {
        // The default also opens local files, but an SVG shouldn't be able to
        // pull in arbitrary files from the machine that's compiling it.
        image_href: ImageHrefResolver {
            resolve_string: Box::new(|_, _, _| None),
            ..ImageHrefResolver::default()
        },
        font: &fonts,
    };
    let tree = usvg::Tree::from_data(data, &usvg::Options::default(), &resolvers)
        .map_err(|e| format!("invalid SVG: {e}"))?;
    if let Some(family) = fonts.missing.lock().unwrap().take() {
        return Err(format!(
            "no font found for text using font-family {family}; install a font or convert the text to outlines"
        ));
    }
    Ok(tree)
}

fn render_svg(tree: &usvg::Tree, width: u32, height: u32) -> Result<Vec<u8>> {
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("image is too large")?;
    let transform = tiny_skia::Transform::from_scale(
        width as f32 / tree.size().width(),
        height as f32 / tree.size().height(),
    );
    resvg::render(tree, transform, &mut pixmap.as_mut());
    Ok(pixmap.take())
}

// MARK: PDF

fn with_first_page<T>(data: &[u8], body: impl FnOnce(&Page<'_>) -> Result<T>) -> Result<T> {
    let pdf = Pdf::new(data.to_vec()).map_err(|e| e.to_string())?;
    body(pdf.pages().first().ok_or("PDF has no pages")?)
}

fn render_pdf(page: &Page<'_>, width: u32, height: u32) -> Result<Vec<u8>> {
    let too_large = |_| "image is too large";
    let width = u16::try_from(width).map_err(too_large)?;
    let height = u16::try_from(height).map_err(too_large)?;

    let warning = Arc::new(Mutex::new(None));
    let sink = warning.clone();
    let settings = InterpreterSettings {
        warning_sink: Arc::new(move |warning| {
            sink.lock().unwrap().get_or_insert(warning);
        }),
        ..Default::default()
    };

    let (page_width, page_height) = page.render_dimensions();
    let transform = Affine::scale_non_uniform(
        width as f64 / page_width as f64,
        height as f64 / page_height as f64,
    ) * page.initial_transform(true).to_kurbo();
    let mut context = RenderContext::new(width, height);
    render_into(
        page,
        &RenderCache::new(),
        &settings,
        &RenderSettings::default(),
        &mut context,
        transform,
    );
    context.flush();
    match warning.lock().unwrap().as_ref() {
        Some(InterpreterWarning::UnsupportedFont) => {
            return Err("PDF uses a font that isn't embedded or isn't supported; \
                embed the font or convert the text to outlines"
                .into());
        }
        Some(InterpreterWarning::ImageDecodeFailure) => {
            return Err("PDF contains an image that couldn't be decoded".into());
        }
        // Annotations aren't part of the artwork.
        _ => {}
    }

    let mut pixmap = Pixmap::new(width, height);
    context.render_with(
        &mut pixmap,
        &mut Resources::default(),
        RasterizerSettings {
            target_init: TargetInit::Clear(TRANSPARENT),
            ..Default::default()
        },
    );
    Ok(pixmap.data_as_u8_slice().to_vec())
}

// MARK: C ABI

/// Validates the output buffer, then fills it with what `render` returns.
unsafe fn write_bgra(
    width: u32,
    height: u32,
    output: *mut u8,
    output_len: usize,
    render: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<()> {
    if width == 0 || height == 0 {
        return Err("image dimensions must be nonzero".into());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or("image is too large")?;
    if output.is_null() || output_len != expected {
        return Err("output must hold exactly width * height * 4 bytes".into());
    }
    let rgba = render()?;
    let output = unsafe { slice::from_raw_parts_mut(output, output_len) };
    for (bgra, rgba) in output.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
        bgra.copy_from_slice(&[rgba[2], rgba[1], rgba[0], rgba[3]]);
    }
    Ok(())
}

unsafe fn write_size(size: (f32, f32), width: *mut f64, height: *mut f64) -> Result<()> {
    if width.is_null() || height.is_null() {
        return Err("output size is NULL".into());
    }
    unsafe {
        *width = size.0.into();
        *height = size.1.into();
    }
    Ok(())
}

/// # Safety
/// All pointers must satisfy the contract in xtrs_raster.h.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xtrs_svg_size(
    data: *const u8,
    len: usize,
    width: *mut f64,
    height: *mut f64,
    error: *mut *mut c_char,
) -> i32 {
    unsafe {
        boundary(error, || {
            let tree = parse_svg(buffer(data, len)?, &*SYSTEM_FONTS)?;
            write_size((tree.size().width(), tree.size().height()), width, height)
        })
    }
}

/// # Safety
/// All pointers must satisfy the contract in xtrs_raster.h.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xtrs_svg_render(
    data: *const u8,
    len: usize,
    width: u32,
    height: u32,
    output: *mut u8,
    output_len: usize,
    error: *mut *mut c_char,
) -> i32 {
    unsafe {
        boundary(error, || {
            let data = buffer(data, len)?;
            write_bgra(width, height, output, output_len, || {
                render_svg(&parse_svg(data, &*SYSTEM_FONTS)?, width, height)
            })
        })
    }
}

/// # Safety
/// All pointers must satisfy the contract in xtrs_raster.h.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xtrs_pdf_page_size(
    data: *const u8,
    len: usize,
    width: *mut f64,
    height: *mut f64,
    error: *mut *mut c_char,
) -> i32 {
    unsafe {
        boundary(error, || {
            let size = with_first_page(buffer(data, len)?, |page| Ok(page.render_dimensions()))?;
            write_size(size, width, height)
        })
    }
}

/// # Safety
/// All pointers must satisfy the contract in xtrs_raster.h.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xtrs_pdf_render(
    data: *const u8,
    len: usize,
    width: u32,
    height: u32,
    output: *mut u8,
    output_len: usize,
    error: *mut *mut c_char,
) -> i32 {
    unsafe {
        boundary(error, || {
            let data = buffer(data, len)?;
            write_bgra(width, height, output, output_len, || {
                with_first_page(data, |page| render_pdf(page, width, height))
            })
        })
    }
}

/// # Safety
/// `error` must be NULL or an unfreed error returned by an `xtrs_` function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xtrs_error_free(error: *mut c_char) {
    unsafe { free_error(error) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svg(body: &str) -> Vec<u8> {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="40" height="20">{body}</svg>"#
        )
        .into_bytes()
    }

    fn pdf(resources: &str, content: &str) -> Vec<u8> {
        format!(
            "%PDF-1.4\n\
            1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
            2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
            3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 40 20]/Resources<<{resources}>>/Contents 4 0 R>>endobj\n\
            4 0 obj<</Length {}>>stream\n{content}\nendstream endobj\n\
            trailer<</Root 1 0 R>>\n%%EOF",
            content.len()
        )
        .into_bytes()
    }

    fn render(
        function: unsafe extern "C" fn(
            *const u8,
            usize,
            u32,
            u32,
            *mut u8,
            usize,
            *mut *mut c_char,
        ) -> i32,
        data: &[u8],
        (width, height): (u32, u32),
    ) -> Result<Vec<u8>> {
        let mut output = vec![0; (width * height * 4) as usize];
        let mut error = std::ptr::null_mut();
        unsafe {
            let status = function(
                data.as_ptr(),
                data.len(),
                width,
                height,
                output.as_mut_ptr(),
                output.len(),
                &mut error,
            );
            if status == 0 {
                return Ok(output);
            }
            let message = crate::ffi::string(error).unwrap().to_owned();
            xtrs_error_free(error);
            Err(message)
        }
    }

    #[test]
    fn renders_premultiplied_bgra_from_the_top_left() {
        // Red at half opacity on the left; nothing on the right or the bottom.
        let svg = svg(r#"<rect width="20" height="10" fill="red" fill-opacity="0.5"/>"#);
        let pdf = pdf(
            "/ExtGState<</A<</ca 0.5>>>>",
            "/A gs 1 0 0 rg 0 10 20 10 re f",
        );
        for output in [
            render(xtrs_svg_render, &svg, (80, 40)).unwrap(),
            render(xtrs_pdf_render, &pdf, (80, 40)).unwrap(),
        ] {
            let pixel = |x: usize, y: usize| &output[(y * 80 + x) * 4..][..4];
            let [b, g, r, a] = pixel(5, 5) else { panic!() };
            assert_eq!((*b, *g), (0, 0));
            assert!((127..=128).contains(r) && (127..=128).contains(a));
            assert_eq!(pixel(60, 5), [0; 4]);
            assert_eq!(pixel(5, 30), [0; 4]);
        }
    }

    #[test]
    fn reports_intrinsic_sizes() {
        let (mut width, mut height) = (0.0, 0.0);
        unsafe {
            let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="1in" height="12pt"/>"#;
            let error = std::ptr::null_mut();
            let status = xtrs_svg_size(svg.as_ptr(), svg.len(), &mut width, &mut height, error);
            assert_eq!((status, width, height), (0, 96.0, 16.0));
            let pdf = pdf("", "");
            let status =
                xtrs_pdf_page_size(pdf.as_ptr(), pdf.len(), &mut width, &mut height, error);
            assert_eq!((status, width, height), (0, 40.0, 20.0));
        }
    }

    #[test]
    fn rejects_invalid_input() {
        assert!(render(xtrs_svg_render, b"nope", (1, 1)).is_err());
        assert!(render(xtrs_pdf_render, b"nope", (1, 1)).is_err());
        assert!(render(xtrs_svg_render, &svg(""), (0, 1)).is_err());
        assert!(render(xtrs_pdf_render, &pdf("", ""), (70_000, 1)).is_err());
        let mut short = [0; 3];
        let svg = svg("");
        let status = unsafe {
            xtrs_svg_render(
                svg.as_ptr(),
                svg.len(),
                1,
                1,
                short.as_mut_ptr(),
                short.len(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(status, 1);
    }

    #[test]
    fn missing_fonts_are_errors() {
        let text = svg(r#"<text y="15" font-family="Nonexistent">Hi</text>"#);
        let error = parse_svg(&text, &FontdbResolver::default()).unwrap_err();
        assert!(error.contains("Nonexistent"), "{error}");

        let pdf = pdf(
            "/Font<</F<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>",
            "BT /F 12 Tf 2 5 Td (Hi) Tj ET",
        );
        let error = render(xtrs_pdf_render, &pdf, (40, 20)).unwrap_err();
        assert!(error.contains("font"), "{error}");
    }

    #[test]
    fn generic_families_use_installed_fonts() {
        let mut db = Database::new();
        db.load_system_fonts();
        if db.is_empty() {
            return;
        }
        set_generic_families(&mut db);
        for family in [
            usvg::fontdb::Family::Serif,
            usvg::fontdb::Family::SansSerif,
            usvg::fontdb::Family::Monospace,
        ] {
            let query = usvg::fontdb::Query {
                families: &[family],
                ..Default::default()
            };
            assert!(db.query(&query).is_some(), "{family:?}");
        }
    }

    #[test]
    fn svgs_cannot_read_local_files() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/Tests/fixtures/pixel.png");
        assert!(std::path::Path::new(path).exists());
        let image = svg(&format!(
            r#"<image width="40" height="20" xlink:href="{path}"/>"#
        ));
        let output = render(xtrs_svg_render, &image, (40, 20)).unwrap();
        assert!(output.iter().all(|byte| *byte == 0));
    }

    #[test]
    fn svgs_can_embed_images() {
        // Tests/fixtures/pixel.png
        let image = svg(
            r#"<image width="40" height="20" preserveAspectRatio="none" xlink:href="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC"/>"#,
        );
        let output = render(xtrs_svg_render, &image, (40, 20)).unwrap();
        assert_eq!(output[..4], [0, 0, 255, 255]);
    }
}
