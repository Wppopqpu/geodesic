//! Generates the Android launcher icon from the bundled Geodesic project.
//!
//! The icon is the same tightly framed SVG export the application produces for
//! `assets/main.geodesic.lisp`, so the launcher art always follows the project
//! document. Gradle consumes the PNGs from `generated/res`; see
//! `android/app/build.gradle`.

use std::path::PathBuf;
use std::{env, fs};

/// Project document the icon is rendered from, relative to the crate root.
const PROJECT_DOCUMENT: &str = "../../assets/main.geodesic.lisp";
/// Extra Android resource root consumed by Gradle.
const GENERATED_RES: &str = "generated/res";
/// Fraction of the icon left free around the artwork on every side.
const PADDING: f32 = 0.1;
/// Android density buckets and their launcher icon edge in pixels.
const DENSITIES: [(&str, u32); 5] = [
    ("mdpi", 48),
    ("hdpi", 72),
    ("xhdpi", 96),
    ("xxhdpi", 144),
    ("xxxhdpi", 192),
];

fn main() {
    println!("cargo:rerun-if-changed={PROJECT_DOCUMENT}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("android") {
        return;
    }
    let svg = render_project_svg();
    // The exported SVG embeds text (captions, axis labels) as vector paths, so
    // the default font-free resolvers are sufficient.
    let tree = resvg::usvg::Tree::from_str(
        &svg,
        &resvg::usvg::Options::default(),
        &resvg::usvg::Resolvers::default(),
    )
    .unwrap_or_else(|error| panic!("failed to parse the rendered launcher SVG: {error}"));
    for (density, edge) in DENSITIES {
        write_icon(&tree, density, edge);
    }
}

/// Loads the bundled project and renders it with the shared export framing.
fn render_project_svg() -> String {
    let source = fs::read_to_string(PROJECT_DOCUMENT)
        .unwrap_or_else(|error| panic!("failed to read {PROJECT_DOCUMENT}: {error}"));
    let project = geodesic_io::load(&source)
        .unwrap_or_else(|error| panic!("failed to load {PROJECT_DOCUMENT}: {error}"));
    geodesic_svg::render_project_for_export(&project, &geodesic_presentation::ViewSpec::default())
        .unwrap_or_else(|error| panic!("failed to render {PROJECT_DOCUMENT} to SVG: {error}"))
}

/// Rasterizes `tree` into a square, centered PNG on a transparent background.
#[allow(
    clippy::cast_precision_loss,
    reason = "Launcher icon edges are small integers that f32 represents exactly."
)]
fn write_icon(tree: &resvg::usvg::Tree, density: &str, edge: u32) {
    let size = tree.size();
    let edge_f = edge as f32;
    let content = edge_f * (1.0 - 2.0 * PADDING);
    let scale = (content / size.width()).min(content / size.height());
    let x = (edge_f - size.width() * scale) / 2.0;
    let y = (edge_f - size.height() * scale) / 2.0;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(x, y);

    let mut pixmap = resvg::tiny_skia::Pixmap::new(edge, edge)
        .unwrap_or_else(|| panic!("failed to allocate a {edge}x{edge} launcher icon pixmap"));
    resvg::render(tree, transform, &mut pixmap.as_mut());

    let directory = PathBuf::from(GENERATED_RES).join(format!("mipmap-{density}"));
    fs::create_dir_all(&directory)
        .unwrap_or_else(|error| panic!("failed to create {}: {error}", directory.display()));
    let path = directory.join("ic_launcher.png");
    pixmap
        .save_png(&path)
        .unwrap_or_else(|error| panic!("failed to write {}: {error}", path.display()));
}
