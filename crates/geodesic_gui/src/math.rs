//! LaTeX typesetting shared by the algebra panel and canvas captions.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::geodesic_core::{Label, ObjectDefinition, ProjectiveLine, ProjectivePoint};
use bevy::prelude::Resource;
use bevy_egui::egui;

/// Upper bound on cached formula layouts before the cache is dropped.
const MAX_CACHED_FORMULAS: usize = 2_048;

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
            font: latex_rust::MathFont::from_bytes(
                crate::geodesic_presentation::TEX_GYRE_DEJAVU_MATH,
            )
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
    use ObjectDefinition as Def;

    let name = label_latex(label);
    let relation = match definition {
        Def::FreePoint(_) | Def::FreeLine(_) => free_latex(definition),
        Def::LineThrough { .. }
        | Def::Ray { .. }
        | Def::Midpoint { .. }
        | Def::TriangleCenter { .. }
        | Def::EtcCenter { .. }
        | Def::PerpendicularBisector { .. }
        | Def::AngleBisector { .. }
        | Def::LineAngleBisector { .. }
        | Def::PointOnLocus { .. }
        | Def::ParallelThrough { .. }
        | Def::PerpendicularThrough { .. }
        | Def::PerpendicularFoot { .. } => straight_latex(definition),
        Def::CircleCenterPoint { .. }
        | Def::CircleDiameter { .. }
        | Def::CircleThreePoints { .. }
        | Def::Semicircle { .. }
        | Def::CircularArc { .. }
        | Def::CircularSector { .. } => circle_latex(definition),
        Def::ConicFivePoints { .. }
        | Def::EllipseFociPoint { .. }
        | Def::HyperbolaFociPoint { .. }
        | Def::ParabolaFocusDirectrix { .. }
        | Def::ConicCenter { .. } => conic_latex(definition),
        Def::FilledPolygon { .. }
        | Def::PolygonArea { .. }
        | Def::RegularPolygon { .. }
        | Def::RegularPolygonVertex { .. } => polygon_latex(definition),
        Def::Segment { .. } | Def::Vector { .. } => styled_latex(definition),
        Def::Intersection { .. } | Def::RemainingIntersection { .. } => {
            intersection_definition_latex(definition)
        }
        Def::CircleCenterRadius { .. } => circle_radius_definition_latex(definition),
        Def::Transformed { .. } => transformed_definition_latex(definition),
        Def::TranslatedPolygon { .. } => translated_polygon_definition_latex(definition),
    };
    format!("{name} {relation}")
}

fn free_latex(definition: &ObjectDefinition) -> String {
    match definition {
        ObjectDefinition::FreePoint(point) => format!("= {}", point_latex(point)),
        ObjectDefinition::FreeLine(line) => format!("= {}", line_latex(line)),
        _ => unreachable!("free_latex receives only free objects"),
    }
}

fn straight_latex(definition: &ObjectDefinition) -> String {
    match definition {
        ObjectDefinition::LineThrough { first, second } => call("Line", &[first, second]),
        ObjectDefinition::Ray { origin, through } => call("Ray", &[origin, through]),
        ObjectDefinition::Midpoint { first, second } => call("Midpoint", &[first, second]),
        ObjectDefinition::TriangleCenter {
            first,
            second,
            third,
            weights,
        } => triangle_center_latex(first, second, third, *weights),
        ObjectDefinition::EtcCenter {
            id,
            first,
            second,
            third,
            mode,
        } => {
            let suffix = if *mode == crate::geodesic_core::Extraversion::Central {
                String::new()
            } else {
                format!(r"^{{\mathrm{{{}}}}}", mode.as_str())
            };
            format!(
                r"= \mathrm{{ETC}}_{{{id}}}{suffix}\left({},\ {},\ {}\right)",
                label_latex(first),
                label_latex(second),
                label_latex(third),
            )
        }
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
        ObjectDefinition::ParallelThrough { point, line } => call("Parallel", &[line, point]),
        ObjectDefinition::PerpendicularThrough { point, line } => {
            call("Perpendicular", &[line, point])
        }
        ObjectDefinition::PerpendicularFoot { point, line } => {
            call("PerpendicularFoot", &[line, point])
        }
        _ => unreachable!("straight_latex receives only straight-line definitions"),
    }
}

fn circle_latex(definition: &ObjectDefinition) -> String {
    match definition {
        ObjectDefinition::CircleCenterPoint { center, point } => call("Circle", &[center, point]),
        ObjectDefinition::CircleDiameter { first, second } => {
            call("CircleWithDiameter", &[first, second])
        }
        ObjectDefinition::CircleThreePoints {
            first,
            second,
            third,
        } => call("Circle", &[first, second, third]),
        ObjectDefinition::Semicircle { start, end } => call("Semicircle", &[start, end]),
        ObjectDefinition::CircularArc { center, start, end } => call("Arc", &[center, start, end]),
        ObjectDefinition::CircularSector { center, start, end } => {
            call("Sector", &[center, start, end])
        }
        _ => unreachable!("circle_latex receives only circular definitions"),
    }
}

fn conic_latex(definition: &ObjectDefinition) -> String {
    match definition {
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
        _ => unreachable!("conic_latex receives only conic definitions"),
    }
}

fn polygon_latex(definition: &ObjectDefinition) -> String {
    match definition {
        ObjectDefinition::FilledPolygon { vertices } => call_many("Polygon", vertices),
        ObjectDefinition::PolygonArea { polygon } => call("Area", &[polygon]),
        ObjectDefinition::RegularPolygon {
            first,
            second,
            sides,
        } => regular_polygon_latex(first, second, *sides),
        ObjectDefinition::RegularPolygonVertex { polygon, index } => {
            regular_polygon_vertex_latex(polygon, *index)
        }
        _ => unreachable!("polygon_latex receives only polygon definitions"),
    }
}

fn styled_latex(definition: &ObjectDefinition) -> String {
    match definition {
        ObjectDefinition::Segment { start, end } => {
            format!(r"= \overline{{{}{}}}", label_latex(start), label_latex(end))
        }
        ObjectDefinition::Vector { start, end } => {
            format!(r"= \vec{{{}{}}}", label_latex(start), label_latex(end))
        }
        _ => unreachable!("styled_latex receives only segments and vectors"),
    }
}

fn intersection_definition_latex(definition: &ObjectDefinition) -> String {
    match definition {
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
        _ => unreachable!("intersection_definition_latex receives only intersections"),
    }
}

fn circle_radius_definition_latex(definition: &ObjectDefinition) -> String {
    let ObjectDefinition::CircleCenterRadius { center, radius } = definition else {
        unreachable!("circle_radius_definition_latex receives only circles by radius");
    };
    circle_radius_latex(center, *radius)
}

fn transformed_definition_latex(definition: &ObjectDefinition) -> String {
    let ObjectDefinition::Transformed { object, transform } = definition else {
        unreachable!("transformed_definition_latex receives only transformed objects");
    };
    transformed_latex(object, transform)
}

fn translated_polygon_definition_latex(definition: &ObjectDefinition) -> String {
    let ObjectDefinition::TranslatedPolygon { polygon, dx, dy } = definition else {
        unreachable!("translated_polygon_definition_latex receives only translated polygons");
    };
    translated_polygon_latex(polygon, *dx, *dy)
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

fn triangle_center_latex(
    first: &Label,
    second: &Label,
    third: &Label,
    weights: [f64; 3],
) -> String {
    let [u, v, w] = weights;
    format!(
        r"= \mathrm{{TriangleCenter}}\left({},\ {},\ {};\ {},\ {},\ {}\right)",
        label_latex(first),
        label_latex(second),
        label_latex(third),
        number(u),
        number(v),
        number(w),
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

fn transformed_latex(
    object: &Label,
    transform: &crate::geodesic_core::TransformDefinition,
) -> String {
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

fn transform_latex(transform: &crate::geodesic_core::TransformDefinition) -> String {
    use crate::geodesic_core::TransformDefinition as T;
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
    use super::{FORMULA_CACHE, MathTypesetting, algebra_latex, label_latex, typeset};
    use crate::geodesic_core::{
        Label, LineAngleBisectorBranch, LocusParameter, ObjectDefinition, ProjectivePoint,
        TransformDefinition,
    };
    use bevy_egui::egui;

    fn label(value: &str) -> Label {
        Label::parse(value).expect("label")
    }

    #[test]
    fn cache_keeps_formulas_for_large_constructions() {
        let font = MathTypesetting::load().font.expect("embedded math font");
        FORMULA_CACHE.with(|cache| cache.borrow_mut().clear());
        for index in 0..800 {
            let latex = format!("x_{{{index}}}");
            assert!(typeset(&font, &latex, 11, egui::Color32::BLACK).is_some());
        }
        FORMULA_CACHE.with(|cache| assert_eq!(cache.borrow().len(), 800));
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
                crate::geodesic_core::ProjectiveLine::new(0.0.into(), 0.0.into(), 1.0.into())
                    .expect("line"),
            ),
        );
        assert!(latex.contains(r"\text{builtin::infinity\_line}"), "{latex}");
        latex_rust::parse(&latex).unwrap_or_else(|error| panic!("{latex} does not parse: {error}"));
    }

    #[test]
    fn generated_formulas_parse_with_the_math_renderer() {
        let definitions = [
            free_definitions(),
            straight_definitions(),
            locus_definitions(),
            intersection_definitions(),
            circular_definitions(),
            conic_and_polygon_definitions(),
            transformed_definition(),
        ]
        .concat();
        for definition in definitions {
            let latex = algebra_latex(&label("object_1"), &definition);
            assert!(!latex.is_empty(), "{definition:?}");
            latex_rust::parse(&latex)
                .unwrap_or_else(|error| panic!("{latex} does not parse: {error}"));
        }
    }

    fn free_definitions() -> Vec<ObjectDefinition> {
        vec![
            ObjectDefinition::FreePoint(ProjectivePoint::real_affine(1.5, -2.0)),
            ObjectDefinition::FreeLine(
                crate::geodesic_core::ProjectiveLine::new(
                    1.0_f64.into(),
                    (-1.0_f64).into(),
                    2.0_f64.into(),
                )
                .expect("line"),
            ),
        ]
    }

    fn straight_definitions() -> Vec<ObjectDefinition> {
        vec![
            ObjectDefinition::LineThrough {
                first: label("A"),
                second: label("B"),
            },
            ObjectDefinition::ParallelThrough {
                point: label("A"),
                line: label("B"),
            },
            ObjectDefinition::PerpendicularThrough {
                point: label("A"),
                line: label("B"),
            },
            ObjectDefinition::PerpendicularFoot {
                point: label("A"),
                line: label("B"),
            },
            ObjectDefinition::Segment {
                start: label("A"),
                end: label("B"),
            },
            ObjectDefinition::Ray {
                origin: label("A"),
                through: label("B"),
            },
            ObjectDefinition::Vector {
                start: label("A"),
                end: label("B"),
            },
            ObjectDefinition::Midpoint {
                first: label("A"),
                second: label("B"),
            },
            ObjectDefinition::TriangleCenter {
                first: label("A"),
                second: label("B"),
                third: label("C"),
                weights: [1.0, 2.0, 3.0],
            },
            ObjectDefinition::PerpendicularBisector {
                first: label("A"),
                second: label("B"),
            },
        ]
    }

    fn locus_definitions() -> Vec<ObjectDefinition> {
        vec![
            ObjectDefinition::AngleBisector {
                first: label("A"),
                vertex: label("B"),
                second: label("C"),
            },
            ObjectDefinition::LineAngleBisector {
                group: label("A"),
                peer: label("B"),
                first: label("C"),
                second: label("D"),
                branch: LineAngleBisectorBranch::Sum,
            },
            ObjectDefinition::PointOnLocus {
                locus: label("A"),
                parameter: LocusParameter::real(0.5),
            },
        ]
    }

    fn intersection_definitions() -> Vec<ObjectDefinition> {
        vec![
            ObjectDefinition::Intersection {
                first: label("A"),
                second: label("B"),
                branch: 1,
            },
            ObjectDefinition::RemainingIntersection {
                first: label("A"),
                second: label("B"),
                excluded: vec![label("C")],
                index: 2,
            },
        ]
    }

    fn circular_definitions() -> Vec<ObjectDefinition> {
        vec![
            ObjectDefinition::CircleCenterPoint {
                center: label("A"),
                point: label("B"),
            },
            ObjectDefinition::CircleDiameter {
                first: label("A"),
                second: label("B"),
            },
            ObjectDefinition::CircleCenterRadius {
                center: label("A"),
                radius: 2.5,
            },
            ObjectDefinition::CircleThreePoints {
                first: label("A"),
                second: label("B"),
                third: label("C"),
            },
            ObjectDefinition::CircularArc {
                center: label("A"),
                start: label("B"),
                end: label("C"),
            },
            ObjectDefinition::CircularSector {
                center: label("A"),
                start: label("B"),
                end: label("C"),
            },
            ObjectDefinition::Semicircle {
                start: label("A"),
                end: label("B"),
            },
        ]
    }

    fn conic_and_polygon_definitions() -> Vec<ObjectDefinition> {
        vec![
            ObjectDefinition::ConicFivePoints {
                first: label("A"),
                second: label("B"),
                third: label("C"),
                fourth: label("D"),
                fifth: label("E"),
            },
            ObjectDefinition::EllipseFociPoint {
                first_focus: label("A"),
                second_focus: label("B"),
                point: label("C"),
            },
            ObjectDefinition::HyperbolaFociPoint {
                first_focus: label("A"),
                second_focus: label("B"),
                point: label("C"),
            },
            ObjectDefinition::ParabolaFocusDirectrix {
                focus: label("A"),
                directrix: label("B"),
            },
            ObjectDefinition::ConicCenter { conic: label("A") },
            ObjectDefinition::FilledPolygon {
                vertices: vec![label("A"), label("B"), label("C")],
            },
            ObjectDefinition::PolygonArea {
                polygon: label("A"),
            },
            ObjectDefinition::TranslatedPolygon {
                polygon: label("A"),
                dx: 1.5,
                dy: -2.0,
            },
            ObjectDefinition::RegularPolygon {
                first: label("A"),
                second: label("B"),
                sides: 5,
            },
            ObjectDefinition::RegularPolygonVertex {
                polygon: label("A"),
                index: 2,
            },
        ]
    }

    fn transformed_definition() -> Vec<ObjectDefinition> {
        vec![ObjectDefinition::Transformed {
            object: label("A"),
            transform: TransformDefinition::ReflectLine { axis: label("B") },
        }]
    }
}
