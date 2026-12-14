//! LaTeX typesetting shared by the algebra panel and canvas captions.

use bevy::prelude::Resource;
use bevy_egui::egui;
use geodesic_core::{Label, ObjectDefinition, ProjectiveLine, ProjectivePoint};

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
            font: latex_rust::MathFont::from_bytes(geodesic_io::TEX_GYRE_DEJAVU_MATH).ok(),
        }
    }
}

/// Paints one LaTeX formula and allocates its layout size.
///
/// Returns the row response for interaction, or a plain text response when the
/// embedded face or the formula cannot be laid out.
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
    let options = latex_rust::EguiOptions {
        font_size_pt: latex_rust::Dim::from_i64(font_size_pt),
        color: latex_rust::Color::rgb(color.r(), color.g(), color.b()),
        display: false,
    };
    let rendered = latex_rust::latex_to_shapes(
        latex,
        font,
        &options,
        egui::Pos2::ZERO,
        ui.ctx().pixels_per_point(),
    );
    let Ok((shapes, rect)) = rendered else {
        return ui.add(egui::Label::new(egui::RichText::new(latex).monospace()).sense(sense));
    };
    let (allocated, response) = ui.allocate_exact_size(rect.size(), sense);
    if highlight {
        ui.painter().rect_filled(
            allocated.expand2(egui::vec2(2.0, 1.0)),
            2.0,
            ui.visuals().selection.bg_fill,
        );
    }
    let offset = allocated.min.to_vec2() - rect.min.to_vec2();
    let mut shapes = shapes;
    for shape in &mut shapes {
        shape.translate(offset);
    }
    ui.painter().extend(shapes);
    response
}

/// Builds the algebra-panel formula for one object definition.
pub(crate) fn algebra_latex(label: &Label, definition: &ObjectDefinition) -> String {
    let name = label_latex(label);
    let relation = match definition {
        ObjectDefinition::FreePoint(point) => format!("= {}", point_latex(point)),
        ObjectDefinition::FreeLine(line) => format!("= {}", line_latex(line)),
        ObjectDefinition::LineThrough { first, second } => call("Line", &[first, second]),
        ObjectDefinition::Intersection { first, second } => call("Intersect", &[first, second]),
        ObjectDefinition::ParallelThrough { point, line } => call("Parallel", &[line, point]),
        ObjectDefinition::PerpendicularThrough { point, line } => {
            call("Perpendicular", &[line, point])
        }
        ObjectDefinition::Segment { start, end } => {
            format!("= \\overline{{{}{}}}", label_latex(start), label_latex(end))
        }
        ObjectDefinition::Ray { origin, through } => call("Ray", &[origin, through]),
        ObjectDefinition::Vector { start, end } => {
            format!("= \\vec{{{}{}}}", label_latex(start), label_latex(end))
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
        ObjectDefinition::CircleCenterRadius { center, radius } => format!(
            "= \\mathrm{{Circle}}\\left({},\\ {}\\right)",
            label_latex(center),
            number(*radius)
        ),
        ObjectDefinition::CircleThreePoints {
            first,
            second,
            third,
        } => call("Circle", &[first, second, third]),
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
        } => format!(
            "= \\mathrm{{RegularPolygon}}\\left({},\\ {},\\ {}\\right)",
            label_latex(first),
            label_latex(second),
            sides
        ),
        ObjectDefinition::PolygonArea { polygon } => call("Area", &[polygon]),
        ObjectDefinition::TranslatedPolygon { polygon, dx, dy } => format!(
            "= \\mathrm{{Translate}}\\left({};\\ {},\\ {}\\right)",
            label_latex(polygon),
            number(*dx),
            number(*dy)
        ),
    };
    format!("{name} {relation}")
}

fn call(name: &str, labels: &[&Label]) -> String {
    let arguments: Vec<_> = labels.iter().map(|label| label_latex(label)).collect();
    format!(
        "= \\mathrm{{{name}}}\\left({}\\right)",
        arguments.join(",\\ ")
    )
}

fn call_many(name: &str, labels: &[Label]) -> String {
    let arguments: Vec<_> = labels.iter().map(label_latex).collect();
    format!(
        "= \\mathrm{{{name}}}\\left({}\\right)",
        arguments.join(",\\ ")
    )
}

/// Formats a label for math mode: single letters stay italic, longer ASCII
/// identifiers become upright text with escaped underscores.
fn label_latex(label: &Label) -> String {
    let text = label.as_str();
    let mut characters = text.chars();
    if let (Some(character), None) = (characters.next(), characters.next())
        && character.is_ascii_alphabetic()
    {
        return text.to_owned();
    }
    format!("\\text{{{}}}", text.replace('_', "\\_"))
}

fn point_latex(point: &ProjectivePoint) -> String {
    let [x, y, z] = point.coordinates();
    if z.im == 0.0 && z.re != 0.0 {
        let x = x / z;
        let y = y / z;
        return format!(
            "\\left({},\\ {}\\right)",
            complex(x.re, x.im),
            complex(y.re, y.im)
        );
    }
    format!(
        "\\left({} : {} : {}\\right)",
        complex(x.re, x.im),
        complex(y.re, y.im),
        complex(z.re, z.im)
    )
}

fn line_latex(line: &ProjectiveLine) -> String {
    let [a, b, c] = line.coefficients();
    format!(
        "{}x + {}y + {} = 0",
        complex(a.re, a.im),
        complex(b.re, b.im),
        complex(c.re, c.im)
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
        assert_eq!(label_latex(&label("point_a")), "\\text{point\\_a}");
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
