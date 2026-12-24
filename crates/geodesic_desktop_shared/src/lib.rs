//! Shared desktop implementation loaded by the GUI and CLI.
//!
//! The re-exports keep the existing Rust APIs visible to both applications
//! while the implementations and their common dependencies are linked into
//! this one Rust dynamic library. Android does not depend on this crate.

pub extern crate geodesic_core;
pub extern crate geodesic_document;
pub extern crate geodesic_etc;
pub extern crate geodesic_io;
pub extern crate geodesic_presentation;
pub extern crate geodesic_svg;

#[cfg(test)]
mod tests {
    use super::geodesic_document::Project;
    use super::geodesic_svg;

    #[test]
    fn shared_exports_render_svg_and_png() {
        let svg = geodesic_svg::render_project(&Project::default()).expect("render SVG");
        assert!(svg.starts_with("<svg"));

        let png = geodesic_svg::render_png(&svg, 1.0).expect("render PNG");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }
}
