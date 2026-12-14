//! Visual constants from the user's `flandre.asy` style library.
//!
//! Lengths are PostScript points (`bp`), the unit used by flandre pens and by
//! [`crate::ObjectStyle`]. The SVG adapter converts them with
//! [`BP_PER_SVG_UNIT`]; the canvas adapter converts them to logical pixels.

/// Ordinary point diameter (`ordinaryPointRadius`, documented as a diameter).
pub const ORDINARY_POINT_DIAMETER_BP: f64 = 3.5;

/// Application default point diameter: twice flandre's ordinary point size.
pub const DEFAULT_POINT_DIAMETER_BP: f64 = 2.0 * ORDINARY_POINT_DIAMETER_BP;

/// Application default trajectory width: twice flandre's main pen width.
pub const DEFAULT_LINE_WIDTH_BP: f64 = 2.0 * MAIN_LINE_WIDTH_BP;

/// Application default highlighted trajectory width: twice flandre's highlight pen.
pub const DEFAULT_HIGHLIGHT_LINE_WIDTH_BP: f64 = 2.0 * HIGHLIGHT_LINE_WIDTH_BP;

/// Main trajectory width (`mainpen`).
pub const MAIN_LINE_WIDTH_BP: f64 = 1.05;

/// Auxiliary trajectory width (`auxpen`).
pub const AUXILIARY_LINE_WIDTH_BP: f64 = 0.75;

/// Highlighted trajectory width (`highlightpen`).
pub const HIGHLIGHT_LINE_WIDTH_BP: f64 = 1.15;

/// Construction trajectory width (`constructionpen`).
pub const CONSTRUCTION_LINE_WIDTH_BP: f64 = 0.7;

/// Scene opacity applied by `render` (`flandreOpacity`).
pub const OPACITY: f64 = 0.90;

/// Palette entry `plum`.
pub const PLUM: &str = "#5A235F";
/// Palette entry `violet`.
pub const VIOLET: &str = "#8E4585";
/// Palette entry `orchid`.
pub const ORCHID: &str = "#B65C9B";
/// Palette entry `rose`.
pub const ROSE: &str = "#D36C9D";
/// Palette entry `blush`.
pub const BLUSH: &str = "#FCECF4";
/// Palette entry `lavender`.
pub const LAVENDER: &str = "#F3E9FA";
/// Palette entry `lilac`.
pub const LILAC: &str = "#E9DCF3";
/// Palette entry `pink`.
pub const PINK: &str = "#F8D9E8";
/// Palette entry `mauve`.
pub const MAUVE: &str = "#EBCFE3";
/// Palette entry `ink`.
pub const INK: &str = "#34203A";
/// Palette entry `mathrose`.
pub const MATHROSE: &str = "#A52D55";
/// Palette entry `emphasis`.
pub const EMPHASIS: &str = "#5146A3";

/// PostScript points per SVG view-box unit.
///
/// flandre's default coordinate unit is one centimetre (`sceneXUnit` in
/// `flandre_render.asy`).
pub const BP_PER_SVG_UNIT: f64 = 28.346_456_7;

/// Asymptote's built-in `dashed` pattern: dash and gap in PostScript points.
pub const DASHED_BP: (f64, f64) = (8.0, 8.0);

/// Asymptote's built-in `dotted` pattern: dash and gap in PostScript points.
pub const DOTTED_BP: (f64, f64) = (0.0, 4.0);
