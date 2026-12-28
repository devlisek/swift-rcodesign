#ifndef XTRS_RASTER_H
#define XTRS_RASTER_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// Functions return 0 on success, 1 on failure. If error is non-NULL, each call
// initializes *error to NULL and supplies an owned UTF-8 message on failure.
// Release it with xtrs_error_free. Output pointers must not alias any input.
// Inputs are borrowed only for the duration of the call, and calls may run
// concurrently. Rust unwinding panics are caught at the ABI.
//
// Render functions stretch the image to width by height pixels and write rows
// from top to bottom, without padding, as premultiplied BGRA in sRGB. output_len
// must be exactly width * height * 4. The background is transparent. On failure
// the contents of output are unspecified.

// The intrinsic size in CSS pixels. Physical units are resolved at 96 DPI.
int32_t xtrs_svg_size(const uint8_t *data, size_t len,
                      double *width, double *height, char **error);

// Text uses the fonts installed on this machine, substituting any that are
// missing. It's an error if there are none. Images must be data URLs; other
// references are ignored.
int32_t xtrs_svg_render(const uint8_t *data, size_t len,
                        uint32_t width, uint32_t height,
                        uint8_t *output, size_t output_len, char **error);

// The size of the first page's crop box in points, after applying its rotation.
int32_t xtrs_pdf_page_size(const uint8_t *data, size_t len,
                           double *width, double *height, char **error);

// Renders the crop box of the first page. Each dimension can be at most 65535.
// It's an error if the page uses fonts that aren't embedded, or has images that
// can't be decoded.
int32_t xtrs_pdf_render(const uint8_t *data, size_t len,
                        uint32_t width, uint32_t height,
                        uint8_t *output, size_t output_len, char **error);

// Accepts NULL. Other values must be returned by an xtrs_ function and freed
// exactly once. Never use the C allocator to free them.
void xtrs_error_free(char *error);

#ifdef __cplusplus
}
#endif
#endif
