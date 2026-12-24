//! Optional PNG rasterization of the deterministic SVG export.
//!
//! This module is compiled only with the `png` feature. It parses the SVG with
//! usvg, renders it with resvg into a tiny-skia pixmap sized from the document
//! tree, and encodes the result as PNG.

use geodesic_core::EvaluationError;
use geodesic_document::Project;
use geodesic_presentation::ViewSpec;

use crate::render_project_in_view;

/// Maximum number of pixels in a PNG raster (256 MiB for the RGBA pixmap).
const MAX_PNG_PIXELS: u64 = 64 * 1024 * 1024;

/// Failure to rasterize an SVG export into PNG bytes.
#[derive(Debug, thiserror::Error)]
pub enum PngError {
    /// The SVG text is not a valid SVG document.
    #[error("failed to parse SVG: {0}")]
    Parse(#[from] resvg::usvg::Error),
    /// The project could not be evaluated before rendering.
    #[error("failed to evaluate the project: {0}")]
    Evaluation(#[from] EvaluationError),
    /// The requested scale is not a finite positive number.
    #[error("PNG scale must be finite and positive, got {scale}")]
    InvalidScale {
        /// The rejected scale.
        scale: f32,
    },
    /// The scaled document has no pixel area or exceeds the PNG size limits.
    #[error("the scaled SVG size is empty or too large")]
    InvalidSize,
    /// The raster exceeds the PNG pixel budget.
    #[error("the {width}x{height} PNG exceeds the {MAX_PNG_PIXELS}-pixel limit")]
    PixelLimit {
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
    },
    /// The raster buffer could not be allocated.
    #[error("failed to allocate a {width}x{height} pixmap")]
    Allocation {
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
    },
    /// The raster image could not be encoded as PNG.
    #[error("failed to encode PNG: {0}")]
    Encode(String),
}

/// Rasterizes `svg` at `scale` into PNG bytes.
///
/// The SVG root size decides the pixel dimensions; `scale` multiplies it, so
/// `1.0` matches the SVG's logical pixels and `2.0` doubles both edges.
///
/// # Errors
///
/// Returns [`PngError::Parse`] when `svg` is not valid SVG,
/// [`PngError::InvalidScale`] when `scale` is not finite and positive, and
/// [`PngError::InvalidSize`], [`PngError::PixelLimit`], or
/// [`PngError::Allocation`] when the scaled canvas cannot be rasterized.
pub fn render_png(svg: &str, scale: f32) -> Result<Vec<u8>, PngError> {
    render_png_with_fonts(svg, scale, &[])
}

/// Rasterizes `svg` at `scale` into PNG bytes with extra font faces.
///
/// `fonts` are raw OpenType/TrueType bytes registered in usvg's font database
/// in order. The deterministic export embeds captions and labels as vector
/// paths, so callers only need this for `<text>` they add themselves.
///
/// # Errors
///
/// Same as [`render_png`].
pub fn render_png_with_fonts(svg: &str, scale: f32, fonts: &[&[u8]]) -> Result<Vec<u8>, PngError> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(PngError::InvalidScale { scale });
    }
    let tree = parse(svg, fonts)?;
    let width = scaled_edge(tree.size().width(), scale)?;
    let height = scaled_edge(tree.size().height(), scale)?;
    check_pixel_limit(width, height)?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)
        .ok_or(PngError::Allocation { width, height })?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
        .encode_png()
        .map_err(|error| error.to_string())
        .map_err(PngError::Encode)
}

/// Renders `project` through `view` and rasterizes it at `scale`.
///
/// # Errors
///
/// Returns [`PngError::Evaluation`] when the project cannot be evaluated, and
/// otherwise the same errors as [`render_png`].
pub fn render_project_png(
    project: &Project,
    view: &ViewSpec,
    scale: f32,
) -> Result<Vec<u8>, PngError> {
    let svg = render_project_in_view(project, view)?;
    render_png(&svg, scale)
}

/// Renders `project` through `view` and rasterizes it at `scale` with extra
/// font faces, see [`render_png_with_fonts`].
///
/// # Errors
///
/// Same as [`render_project_png`].
pub fn render_project_png_with_fonts(
    project: &Project,
    view: &ViewSpec,
    scale: f32,
    fonts: &[&[u8]],
) -> Result<Vec<u8>, PngError> {
    let svg = render_project_in_view(project, view)?;
    render_png_with_fonts(&svg, scale, fonts)
}

/// Parses `svg`, registering `fonts` for any text it carries.
fn parse(svg: &str, fonts: &[&[u8]]) -> Result<resvg::usvg::Tree, PngError> {
    let database = font_database(fonts);
    let resolver = resvg::usvg::FontdbResolver::new(move || database);
    let resolvers = resvg::usvg::Resolvers {
        font: &resolver,
        ..resvg::usvg::Resolvers::default()
    };
    resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default(), &resolvers)
        .map_err(PngError::from)
}

/// Builds a font database from raw font bytes.
///
/// The first registered face also becomes the serif default, the family usvg
/// falls back to when the SVG names no available family.
fn font_database(fonts: &[&[u8]]) -> resvg::usvg::fontdb::Database {
    let mut database = resvg::usvg::fontdb::Database::new();
    for font in fonts {
        database.load_font_data(font.to_vec());
    }
    let default_family = database
        .faces()
        .next()
        .and_then(|face| face.families.first().map(|(family, _)| family.clone()));
    if let Some(family) = default_family {
        database.set_serif_family(family);
    }
    database
}

/// Rounds a document edge times `scale` to a positive pixel count.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "The value is checked to be a positive whole number within u32 first."
)]
fn scaled_edge(value: f32, scale: f32) -> Result<u32, PngError> {
    let pixels = (f64::from(value) * f64::from(scale)).round();
    if !(1.0..=f64::from(u32::MAX)).contains(&pixels) {
        return Err(PngError::InvalidSize);
    }
    Ok(pixels as u32)
}

fn check_pixel_limit(width: u32, height: u32) -> Result<(), PngError> {
    if u64::from(width) * u64::from(height) > MAX_PNG_PIXELS {
        return Err(PngError::PixelLimit { width, height });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{PngError, check_pixel_limit};

    #[test]
    fn pixel_limit_includes_boundary_and_rejects_large_products() {
        assert!(check_pixel_limit(8192, 8192).is_ok());
        assert!(check_pixel_limit(67_108_864, 1).is_ok());
        assert!(matches!(
            check_pixel_limit(67_108_865, 1),
            Err(PngError::PixelLimit {
                width: 67_108_865,
                height: 1
            })
        ));
        assert!(matches!(
            check_pixel_limit(8193, 8192),
            Err(PngError::PixelLimit { .. })
        ));
        assert!(matches!(
            check_pixel_limit(u32::MAX, u32::MAX),
            Err(PngError::PixelLimit { .. })
        ));
    }
}
