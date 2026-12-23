//! LaTeX typesetting shared by the algebra panel and canvas captions.

use std::cell::RefCell;
use std::collections::HashMap;

use bevy::prelude::Resource;
use bevy_egui::egui;
use geodesic_core::{Label, ObjectDefinition, ProjectiveLine, ProjectivePoint};

/// Upper bound on cached formula layouts before the cache is dropped.
const MAX_CACHED_FORMULAS: usize = 256;

/// The embedded math face used to draw LaTeX.
///
/// The face is optional so a font failure degrades to plain text instead of
/// aborting the application.
#[derive(Resource)]
pub(crate) struct MathTypesetting {
    pub(crate) font: Option<latex_rust::MathFont>,
}

impl MathTypesetting {
    pub(crate) fn load() -> Self {
        Self {
            font: latex_rust::MathFont::from_bytes(geodesic_presentation::TEX_GYRE_DEJAVU_MATH)
                .ok(),
        }
    }
}

/// Paints one LaTeX formula and allocates its layout size.
///
/// Returns the row response for interaction, or a plain text response when the
/// embedded face or the formula cannot be laid out.
/// One laid-out formula anchored at the origin.
#[derive(Clone)]
struct TypesetFormula {
    shapes: Vec<egui::Shape>,
    rect: egui::Rect,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct FormulaKey {
    latex: String,
    font_size_pt: i64,
    color: [u8; 4],
}

thread_local! {
    static FORMULA_CACHE: RefCell<HashMap<FormulaKey, Option<TypesetFormula>>> =
        RefCell::new(HashMap::new());
}

/// Lays out a formula at the origin, reusing the cached result when possible.
///
/// The cache keeps layout off the per-frame path; only the first frame for a
/// given formula pays for parsing and tessellation.
fn typeset(
    font: &latex_rust::MathFont,
    latex: &str,
    font_size_pt: i64,
    color: egui::Color32,
) -> Option<TypesetFormula> {
    let key = FormulaKey {
        latex: latex.to_owned(),
        font_size_pt,
        color: color.to_array(),
    };
    if let Some(cached) = FORMULA_CACHE.with(|cache| cache.borrow().get(&key).cloned()) {
        return cached;
    }
    let options = latex_rust::EguiOptions {
        font_size_pt: latex_rust::Dim::from_i64(font_size_pt),
        color: latex_rust::Color::rgb(color.r(), color.g(), color.b()),
        display: false,
    };
    // The egui backend sizes glyphs in device pixels (`em * pixels_per_point`),
    // but egui painters work in points. Ask for a ratio of one so the shapes
    // keep their logical size on every display.
    let value = latex_rust::latex_to_shapes(latex, font, &options, egui::Pos2::ZERO, 1.0)
        .ok()
        .map(|(shapes, rect)| TypesetFormula { shapes, rect });
    FORMULA_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() >= MAX_CACHED_FORMULAS {
            cache.clear();
        }
        cache.insert(key, value.clone());
    });
    value
}

/// Paints a cached formula with its top-left at `position`.
///
/// Returns `false` when the formula cannot be laid out.
pub(crate) fn paint_latex_at(
    painter: &egui::Painter,
    font: &latex_rust::MathFont,
    latex: &str,
    font_size_pt: i64,
    color: egui::Color32,
    position: egui::Pos2,
) -> bool {
    let Some(formula) = typeset(font, latex, font_size_pt, color) else {
        return false;
    };
    paint_formula(painter, formula, position);
    true
}

/// Lays out `latex` and returns its size in egui points.
pub(crate) fn latex_size(
    font: &latex_rust::MathFont,
    latex: &str,
    font_size_pt: i64,
    color: egui::Color32,
) -> Option<egui::Vec2> {
    typeset(font, latex, font_size_pt, color).map(|formula| formula.rect.size())
}

/// Lays out `latex` and returns its ink rectangle in egui points.
pub(crate) fn latex_rect(
    font: &latex_rust::MathFont,
    latex: &str,
    font_size_pt: i64,
    color: egui::Color32,
) -> Option<egui::Rect> {
    typeset(font, latex, font_size_pt, color).map(|formula| formula.rect)
}

fn paint_formula(painter: &egui::Painter, formula: TypesetFormula, position: egui::Pos2) {
    // Align the layout origin, not the ink bounds, so the canvas and the SVG
    // exporter place the same formula at the same coordinates.
    let offset = position.to_vec2();
    let mut shapes = formula.shapes;
    for shape in &mut shapes {
        shape.translate(offset);
    }
    painter.extend(shapes);
}

#[allow(
    clippy::too_many_arguments,
    reason = "The paint options stay explicit at the two call sites."
)]
pub(crate) fn paint_latex(
    ui: &mut egui::Ui,
    typesetting: &MathTypesetting,
    latex: &str,
    color: egui::Color32,
    font_size_pt: i64,
    sense: egui::Sense,
    highlight: bool,
) -> egui::Response {
    let Some(font) = typesetting.font.as_ref() else {
        return ui.add(egui::Label::new(egui::RichText::new(latex).monospace()).sense(sense));
    };
    let Some(formula) = typeset(font, latex, font_size_pt, color) else {
        return ui.add(egui::Label::new(egui::RichText::new(latex).monospace()).sense(sense));
    };
    let (allocated, response) = ui.allocate_exact_size(formula.rect.size(), sense);
    if highlight {
        ui.painter().rect_filled(
            allocated.expand2(egui::vec2(2.0, 1.0)),
            2.0,
            ui.visuals().selection.bg_fill,
        );
    }
    paint_formula(ui.painter(), formula, allocated.min);
    response
}

/// Builds the algebra-panel formula for one object definition.
pub(crate) fn algebra_latex(label: &Label, definition: &ObjectDefinition) -> String {
    let name = label_latex(label);
    let relation = match definition {
        ObjectDefinition::FreePoint(point) => format!("= {}", point_latex(point)),
        ObjectDefinition::FreeLine(line) => format!("= {}", line_latex(line)),
        ObjectDefinition::LineThrough { first, second } => call("Line", &[first, second]),
        ObjectDefinition::Intersection {
            first,
            second,
            branch,
        } => intersection_latex(first, second, *branch),
        ObjectDefinition::RemainingIntersection {
            first,
            second,
            excluded,
            index,
        } => remaining_intersection_latex(first, second, excluded, *index),
        ObjectDefinition::ParallelThrough { point, line } => call("Parallel", &[line, point]),
        ObjectDefinition::PerpendicularThrough { point, line } => {
            call("Perpendicular", &[line, point])
        }
        ObjectDefinition::Segment { start, end } => {
            format!(r"= \overline{{{}{}}}", label_latex(start), label_latex(end))
        }
        ObjectDefinition::Ray { origin, through } => call("Ray", &[origin, through]),
        ObjectDefinition::Vector { start, end } => {
            format!(r"= \vec{{{}{}}}", label_latex(start), label_latex(end))
        }
        ObjectDefinition::Midpoint { first, second } => call("Midpoint", &[first, second]),
        ObjectDefinition::PerpendicularBisector { first, second } => {
            call("PerpBisector", &[first, second])
        }
        ObjectDefinition::AngleBisector {
            first,
            vertex,
            second,
        } => call("AngleBisector", &[first, vertex, second]),
        ObjectDefinition::LineAngleBisector { first, second, .. } => {
            call("AngleBisector", &[first, second])
        }
        ObjectDefinition::PointOnLocus { locus, .. } => call("Point", &[locus]),
        ObjectDefinition::CircleCenterPoint { center, point } => call("Circle", &[center, point]),
        ObjectDefinition::CircleCenterRadius { center, radius } => {
            circle_radius_latex(center, *radius)
        }
        ObjectDefinition::CircleThreePoints {
            first,
            second,
            third,
        } => call("Circle", &[first, second, third]),
        ObjectDefinition::ConicFivePoints {
            first,
            second,
            third,
            fourth,
            fifth,
        } => call("Conic", &[first, second, third, fourth, fifth]),
        ObjectDefinition::EllipseFociPoint {
            first_focus,
            second_focus,
            point,
        } => call("Ellipse", &[first_focus, second_focus, point]),
        ObjectDefinition::HyperbolaFociPoint {
            first_focus,
            second_focus,
            point,
        } => call("Hyperbola", &[first_focus, second_focus, point]),
        ObjectDefinition::ParabolaFocusDirectrix { focus, directrix } => {
            call("Parabola", &[focus, directrix])
        }
        ObjectDefinition::ConicCenter { conic } => call("Center", &[conic]),
        ObjectDefinition::CircularArc { center, start, end } => call("Arc", &[center, start, end]),
        ObjectDefinition::CircularSector { center, start, end } => {
            call("Sector", &[center, start, end])
        }
        ObjectDefinition::Semicircle { start, end } => call("Semicircle", &[start, end]),
        ObjectDefinition::FilledPolygon { vertices } => call_many("Polygon", vertices),
        ObjectDefinition::RegularPolygon {
            first,
            second,
            sides,
        } => regular_polygon_latex(first, second, *sides),
        ObjectDefinition::RegularPolygonVertex { polygon, index } => {
            regular_polygon_vertex_latex(polygon, *index)
        }
        ObjectDefinition::PolygonArea { polygon } => call("Area", &[polygon]),
        ObjectDefinition::Transformed { object, transform } => transformed_latex(object, transform),
        ObjectDefinition::TranslatedPolygon { polygon, dx, dy } => {
            translated_polygon_latex(polygon, *dx, *dy)
        }
    };
    format!("{name} {relation}")
}

fn intersection_latex(first: &Label, second: &Label, branch: u32) -> String {
    format!(
        r"= \mathrm{{Intersect}}\left({},\ {},\ {branch}\right)",
        label_latex(first),
        label_latex(second),
    )
}

fn remaining_intersection_latex(
    first: &Label,
    second: &Label,
    excluded: &[Label],
    index: u32,
) -> String {
    let excluded = excluded
        .iter()
        .map(label_latex)
        .collect::<Vec<_>>()
        .join(r",\ ");
    let excluded = if excluded.is_empty() {
        String::new()
    } else {
        format!(r"\setminus\left\{{{excluded}\right\}}")
    };
    format!(
        r"= \mathrm{{Intersect}}_{{\mathrm{{remaining}}}}\left({},\ {},\ {index}\right){excluded}",
        label_latex(first),
        label_latex(second),
    )
}

fn circle_radius_latex(center: &Label, radius: f64) -> String {
    format!(
        r"= \mathrm{{Circle}}\left({},\ {}\right)",
        label_latex(center),
        number(radius),
    )
}

fn regular_polygon_latex(first: &Label, second: &Label, sides: u32) -> String {
    format!(
        r"= \mathrm{{RegularPolygon}}\left({},\ {},\ {sides}\right)",
        label_latex(first),
        label_latex(second),
    )
}

fn regular_polygon_vertex_latex(polygon: &Label, index: u32) -> String {
    format!(
        r"= \mathrm{{Vertex}}\left({},\ {index}\right)",
        label_latex(polygon),
    )
}

fn transformed_latex(object: &Label, transform: &geodesic_core::TransformDefinition) -> String {
    format!(
        r"= \mathrm{{Transform}}\left({};\ {}\right)",
        label_latex(object),
        transform_latex(transform),
    )
}

fn translated_polygon_latex(polygon: &Label, dx: f64, dy: f64) -> String {
    format!(
        r"= \mathrm{{Translate}}\left({};\ {},\ {}\right)",
        label_latex(polygon),
        number(dx),
        number(dy),
    )
}

fn transform_latex(transform: &geodesic_core::TransformDefinition) -> String {
    use geodesic_core::TransformDefinition as T;
    let pair = |first: &Label, second: &Label| {
        format!(r"{},\ {}", label_latex(first), label_latex(second))
    };
    match transform {
        T::ReflectLine { axis } => {
            format!(r"\mathrm{{Reflect}}\left({}\right)", label_latex(axis))
        }
        T::ReflectPoint { center } => {
            format!(r"\mathrm{{HalfTurn}}\left({}\right)", label_latex(center))
        }
        T::Translate { from, to } => {
            format!(r"\mathrm{{Translate}}\left({}\right)", pair(from, to))
        }
        T::Rotate { center, from, to } => format!(
            r"\mathrm{{Rotate}}\left({};\ {}\right)",
            label_latex(center),
            pair(from, to),
        ),
        T::Dilate { center, from, to } => format!(
            r"\mathrm{{Dilate}}\left({};\ {}\right)",
            label_latex(center),
            pair(from, to),
        ),
        T::RotatePairs {
            first,
            first_image,
            second,
            second_image,
        } => format!(
            r"\mathrm{{Rotate}}\left({};\ {}\right)",
            pair(first, first_image),
            pair(second, second_image),
        ),
    }
}

fn call(name: &str, labels: &[&Label]) -> String {
    let arguments: Vec<_> = labels.iter().map(|label| label_latex(label)).collect();
    format!(
        r"= \mathrm{{{name}}}\left({}\right)",
        arguments.join(r",\ "),
    )
}

fn call_many(name: &str, labels: &[Label]) -> String {
    let arguments: Vec<_> = labels.iter().map(label_latex).collect();
    format!(
        r"= \mathrm{{{name}}}\left({}\right)",
        arguments.join(r",\ "),
    )
}

/// Formats a label for math mode: single letters stay italic, longer ASCII
/// identifiers become upright text with escaped underscores.
pub(crate) fn label_latex(label: &Label) -> String {
    let text = label.as_str();
    let mut characters = text.chars();
    if let (Some(character), None) = (characters.next(), characters.next())
        && character.is_ascii_alphabetic()
    {
        return text.to_owned();
    }
    format!(r"\text{{{}}}", text.replace('_', r"\_"))
}

fn point_latex(point: &ProjectivePoint) -> String {
    let [x, y, z] = point.coordinates();
    if z.im == 0.0 && z.re != 0.0 {
        let x = x / z;
        let y = y / z;
        return format!(
            r"\left({},\ {}\right)",
            complex(x.re, x.im),
            complex(y.re, y.im),
        );
    }
    format!(
        r"\left({} : {} : {}\right)",
        complex(x.re, x.im),
        complex(y.re, y.im),
        complex(z.re, z.im),
    )
}

fn line_latex(line: &ProjectiveLine) -> String {
    let [a, b, c] = line.coefficients();
    format!(
        "{}x + {}y + {} = 0",
        complex(a.re, a.im),
        complex(b.re, b.im),
        complex(c.re, c.im),
    )
}

#[allow(
    clippy::float_cmp,
    reason = "Exact zero checks only normalize the displayed sign; no value is accumulated."
)]
fn number(value: f64) -> String {
    let value = if value == 0.0 { 0.0 } else { value };
    format!("{value}")
}

#[allow(
    clippy::float_cmp,
    reason = "Exact zero and unit checks only choose a display form."
)]
fn complex(re: f64, im: f64) -> String {
    if im == 0.0 {
        return number(re);
    }
    let magnitude = if im.abs() == 1.0 {
        "i".to_owned()
    } else {
        format!("{}i", number(im.abs()))
    };
    if re == 0.0 {
        if im < 0.0 {
            format!("-{magnitude}")
        } else {
            magnitude
        }
    } else if im < 0.0 {
        format!("{} - {magnitude}", number(re))
    } else {
        format!("{} + {magnitude}", number(re))
    }
}

#[cfg(test)]
mod tests {
    use super::{algebra_latex, label_latex};
    use geodesic_core::{Label, ObjectDefinition, ProjectivePoint};

    fn label(value: &str) -> Label {
        Label::parse(value).expect("label")
    }

    #[test]
    fn labels_stay_math_italic_only_when_they_are_one_letter() {
        assert_eq!(label_latex(&label("A")), "A");
        assert_eq!(label_latex(&label("point_a")), r"\text{point\_a}");
        assert_eq!(
            label_latex(&label("builtin::infinity_line")),
            r"\text{builtin::infinity\_line}",
        );
    }

    #[test]
    fn namespaced_labels_with_colons_and_underscores_parse() {
        let name = label("builtin::infinity_line");
        let latex = algebra_latex(
            &name,
            &ObjectDefinition::FreeLine(
                geodesic_core::ProjectiveLine::new(0.0.into(), 0.0.into(), 1.0.into())
                    .expect("line"),
            ),
        );
        assert!(latex.contains(r"\text{builtin::infinity\_line}"), "{latex}");
        latex_rust::parse(&latex).unwrap_or_else(|error| panic!("{latex} does not parse: {error}"));
    }

    #[test]
    fn generated_formulas_parse_with_the_math_renderer() {
        let definitions = [
            ObjectDefinition::FreePoint(ProjectivePoint::real_affine(1.5, -2.0)),
            ObjectDefinition::FreeLine(
                geodesic_core::ProjectiveLine::new(
                    1.0_f64.into(),
                    (-1.0_f64).into(),
                    2.0_f64.into(),
                )
                .expect("line"),
            ),
            ObjectDefinition::Segment {
                start: label("A"),
                end: label("point_b"),
            },
            ObjectDefinition::FilledPolygon {
                vertices: vec![label("A"), label("B"), label("C")],
            },
            ObjectDefinition::CircleCenterRadius {
                center: label("O"),
                radius: 2.5,
            },
        ];
        for definition in definitions {
            let latex = algebra_latex(&label("object_1"), &definition);
            latex_rust::parse(&latex)
                .unwrap_or_else(|error| panic!("{latex} does not parse: {error}"));
        }
    }
}
