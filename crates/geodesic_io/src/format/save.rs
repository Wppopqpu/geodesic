use std::collections::BTreeSet;
use std::fmt::Write;

use geodesic_core::{Label, LocusParameter, ObjectDefinition};
use geodesic_document::Project;

use crate::SCHEMA_VERSION;

use super::metadata::{write_annotations, write_scripts, write_styles};
use super::transform::write_transform;

/// Serializes a project into canonical deterministic S-expression text.
#[must_use]
pub fn save(project: &Project) -> String {
    let mut output = format!("(geodesic {SCHEMA_VERSION}");
    write_definitions(&mut output, project);
    write_scripts(&mut output, project);
    write_styles(&mut output, project);
    write_annotations(&mut output, project);
    output.push(')');
    pretty_document(&output)
}

/// Writes every definition at most once, in dependency order.
fn write_definitions(output: &mut String, project: &Project) {
    let definitions: Vec<_> = project.construction.definitions().collect();
    let mut written = BTreeSet::new();
    while written.len() < definitions.len() {
        let mut progressed = false;
        for (label, definition) in &definitions {
            if !written.contains(*label) && dependencies_written(definition, &written) {
                write_definition(output, label, definition);
                written.insert((*label).clone());
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }
}

fn pretty_document(document: &str) -> String {
    let forms = top_level_forms(document);
    let Some(first_form) = forms.first() else {
        return document.to_owned();
    };
    let header_end = first_form.as_ptr() as usize - document.as_ptr() as usize;
    format!(
        "{}\n  {}\n)",
        document[..header_end].trim_end(),
        forms.join("\n  "),
    )
}

/// Collects the depth-one forms of a document, ignoring parentheses in strings.
fn top_level_forms(document: &str) -> Vec<&str> {
    let mut scanner = FormScanner::default();
    let mut forms = Vec::new();
    for (index, character) in document.char_indices() {
        if let Some(start) = scanner.advance(character, index) {
            forms.push(&document[start..=index]);
        }
    }
    forms
}

#[derive(Default)]
struct FormScanner {
    depth: usize,
    in_string: bool,
    escaped: bool,
    form_start: Option<usize>,
}

impl FormScanner {
    /// Feeds one character, returning the start of a form when it closes.
    fn advance(&mut self, character: char, index: usize) -> Option<usize> {
        if self.in_string {
            self.advance_string(character);
            return None;
        }
        match character {
            '"' => self.in_string = true,
            '(' => {
                if self.depth == 1 {
                    self.form_start = Some(index);
                }
                self.depth += 1;
            }
            ')' => {
                self.depth -= 1;
                if self.depth == 1 {
                    return self.form_start.take();
                }
            }
            _ => {}
        }
        None
    }

    fn advance_string(&mut self, character: char) {
        if self.escaped {
            self.escaped = false;
        } else if character == '\\' {
            self.escaped = true;
        } else if character == '"' {
            self.in_string = false;
        }
    }
}

fn dependencies_written(definition: &ObjectDefinition, written: &BTreeSet<Label>) -> bool {
    match definition {
        ObjectDefinition::FreePoint(_) | ObjectDefinition::FreeLine(_) => true,
        ObjectDefinition::FilledPolygon { .. }
        | ObjectDefinition::PolygonArea { .. }
        | ObjectDefinition::TranslatedPolygon { .. }
        | ObjectDefinition::RegularPolygon { .. }
        | ObjectDefinition::RegularPolygonVertex { .. } => {
            polygon_dependencies_written(definition, written)
        }
        ObjectDefinition::LineThrough { .. }
        | ObjectDefinition::Intersection { .. }
        | ObjectDefinition::Segment { .. }
        | ObjectDefinition::Vector { .. }
        | ObjectDefinition::Midpoint { .. }
        | ObjectDefinition::PerpendicularBisector { .. }
        | ObjectDefinition::AngleBisector { .. }
        | ObjectDefinition::LineAngleBisector { .. }
        | ObjectDefinition::ParallelThrough { .. }
        | ObjectDefinition::PerpendicularThrough { .. }
        | ObjectDefinition::PerpendicularFoot { .. }
        | ObjectDefinition::Ray { .. }
        | ObjectDefinition::PointOnLocus { .. } => {
            straight_dependencies_written(definition, written)
        }
        ObjectDefinition::CircleCenterPoint { .. }
        | ObjectDefinition::CircleDiameter { .. }
        | ObjectDefinition::CircleCenterRadius { .. }
        | ObjectDefinition::CircleThreePoints { .. }
        | ObjectDefinition::ConicFivePoints { .. }
        | ObjectDefinition::EllipseFociPoint { .. }
        | ObjectDefinition::HyperbolaFociPoint { .. }
        | ObjectDefinition::ParabolaFocusDirectrix { .. }
        | ObjectDefinition::ConicCenter { .. } => conic_dependencies_written(definition, written),
        ObjectDefinition::CircularArc { .. }
        | ObjectDefinition::CircularSector { .. }
        | ObjectDefinition::Semicircle { .. } => curve_dependencies_written(definition, written),
        ObjectDefinition::RemainingIntersection { .. } | ObjectDefinition::Transformed { .. } => {
            compound_dependencies_written(definition, written)
        }
    }
}

fn written_all(written: &BTreeSet<Label>, labels: &[&Label]) -> bool {
    labels.iter().all(|label| written.contains(*label))
}

fn polygon_dependencies_written(definition: &ObjectDefinition, written: &BTreeSet<Label>) -> bool {
    match definition {
        ObjectDefinition::FilledPolygon { vertices } => {
            vertices.iter().all(|vertex| written.contains(vertex))
        }
        ObjectDefinition::PolygonArea { polygon }
        | ObjectDefinition::TranslatedPolygon { polygon, .. }
        | ObjectDefinition::RegularPolygonVertex { polygon, .. } => written.contains(polygon),
        ObjectDefinition::RegularPolygon { first, second, .. } => {
            written_all(written, &[first, second])
        }
        _ => unreachable!("dependencies_written routes only polygons here"),
    }
}

fn straight_dependencies_written(definition: &ObjectDefinition, written: &BTreeSet<Label>) -> bool {
    match definition {
        ObjectDefinition::LineThrough { first, second }
        | ObjectDefinition::Intersection { first, second, .. }
        | ObjectDefinition::Segment {
            start: first,
            end: second,
        }
        | ObjectDefinition::Vector {
            start: first,
            end: second,
        }
        | ObjectDefinition::Midpoint { first, second }
        | ObjectDefinition::PerpendicularBisector { first, second }
        | ObjectDefinition::LineAngleBisector { first, second, .. } => {
            written_all(written, &[first, second])
        }
        ObjectDefinition::ParallelThrough { point, line }
        | ObjectDefinition::PerpendicularThrough { point, line }
        | ObjectDefinition::PerpendicularFoot { point, line } => {
            written_all(written, &[point, line])
        }
        ObjectDefinition::Ray { origin, through } => written_all(written, &[origin, through]),
        ObjectDefinition::PointOnLocus { locus, .. } => written.contains(locus),
        ObjectDefinition::AngleBisector {
            first,
            vertex,
            second,
        } => written_all(written, &[first, vertex, second]),
        _ => unreachable!("dependencies_written routes only straight objects here"),
    }
}

fn conic_dependencies_written(definition: &ObjectDefinition, written: &BTreeSet<Label>) -> bool {
    match definition {
        ObjectDefinition::CircleCenterPoint { center, point } => {
            written_all(written, &[center, point])
        }
        ObjectDefinition::CircleDiameter { first, second } => {
            written_all(written, &[first, second])
        }
        ObjectDefinition::CircleCenterRadius { center, .. } => written.contains(center),
        ObjectDefinition::CircleThreePoints {
            first,
            second,
            third,
        } => written_all(written, &[first, second, third]),
        ObjectDefinition::ConicFivePoints {
            first,
            second,
            third,
            fourth,
            fifth,
        } => written_all(written, &[first, second, third, fourth, fifth]),
        ObjectDefinition::EllipseFociPoint {
            first_focus,
            second_focus,
            point,
        }
        | ObjectDefinition::HyperbolaFociPoint {
            first_focus,
            second_focus,
            point,
        } => written_all(written, &[first_focus, second_focus, point]),
        ObjectDefinition::ParabolaFocusDirectrix { focus, directrix } => {
            written_all(written, &[focus, directrix])
        }
        ObjectDefinition::ConicCenter { conic } => written.contains(conic),
        _ => unreachable!("dependencies_written routes only conics here"),
    }
}

fn curve_dependencies_written(definition: &ObjectDefinition, written: &BTreeSet<Label>) -> bool {
    match definition {
        ObjectDefinition::CircularArc { center, start, end }
        | ObjectDefinition::CircularSector { center, start, end } => {
            written_all(written, &[center, start, end])
        }
        ObjectDefinition::Semicircle { start, end } => written_all(written, &[start, end]),
        _ => unreachable!("dependencies_written routes only curves here"),
    }
}

fn compound_dependencies_written(definition: &ObjectDefinition, written: &BTreeSet<Label>) -> bool {
    match definition {
        ObjectDefinition::RemainingIntersection {
            first,
            second,
            excluded,
            ..
        } => {
            written_all(written, &[first, second])
                && excluded.iter().all(|excluded| written.contains(excluded))
        }
        ObjectDefinition::Transformed { object, transform } => {
            written.contains(object)
                && transform
                    .dependencies()
                    .iter()
                    .all(|dependency| written.contains(*dependency))
        }
        _ => unreachable!("dependencies_written routes only compound objects here"),
    }
}

fn write_definition(output: &mut String, label: &Label, definition: &ObjectDefinition) {
    match definition {
        ObjectDefinition::FreePoint(_) | ObjectDefinition::FreeLine(_) => {
            write_free_object(output, label, definition);
        }
        ObjectDefinition::FilledPolygon { .. }
        | ObjectDefinition::TranslatedPolygon { .. }
        | ObjectDefinition::PolygonArea { .. }
        | ObjectDefinition::RegularPolygon { .. }
        | ObjectDefinition::RegularPolygonVertex { .. } => {
            write_polygon(output, label, definition);
        }
        ObjectDefinition::Transformed { .. }
        | ObjectDefinition::RemainingIntersection { .. }
        | ObjectDefinition::PointOnLocus { .. }
        | ObjectDefinition::LineAngleBisector { .. } => {
            write_special(output, label, definition);
        }
        ObjectDefinition::CircleCenterPoint { .. }
        | ObjectDefinition::CircleDiameter { .. }
        | ObjectDefinition::CircleCenterRadius { .. }
        | ObjectDefinition::CircleThreePoints { .. } => write_circle(output, label, definition),
        ObjectDefinition::ConicFivePoints { .. }
        | ObjectDefinition::EllipseFociPoint { .. }
        | ObjectDefinition::HyperbolaFociPoint { .. }
        | ObjectDefinition::ParabolaFocusDirectrix { .. }
        | ObjectDefinition::ConicCenter { .. } => write_conic(output, label, definition),
        ObjectDefinition::CircularArc { .. }
        | ObjectDefinition::CircularSector { .. }
        | ObjectDefinition::Semicircle { .. } => write_arc(output, label, definition),
        _ => write_relation(output, label, definition),
    }
}

fn write_free_object(output: &mut String, label: &Label, definition: &ObjectDefinition) {
    match definition {
        ObjectDefinition::FreePoint(point) => {
            let [x, y, z] = point.coordinates();
            if z.im.abs() < geodesic_core::STANDARD_PRECISION
                && (z.re - 1.0).abs() < geodesic_core::STANDARD_PRECISION
                && x.im.abs() < geodesic_core::STANDARD_PRECISION
                && y.im.abs() < geodesic_core::STANDARD_PRECISION
            {
                let _ = write!(output, " (point {label} {} {})", x.re, y.re);
            } else {
                let _ = write!(
                    output,
                    " (point_complex {label} {} {} {} {} {} {})",
                    x.re, x.im, y.re, y.im, z.re, z.im,
                );
            }
        }
        ObjectDefinition::FreeLine(line) => {
            let [a, b, c] = line.coefficients();
            if a.im.abs() < geodesic_core::STANDARD_PRECISION
                && b.im.abs() < geodesic_core::STANDARD_PRECISION
                && c.im.abs() < geodesic_core::STANDARD_PRECISION
            {
                let _ = write!(output, " (line {label} {} {} {})", a.re, b.re, c.re);
            } else {
                let _ = write!(
                    output,
                    " (line_complex {label} {} {} {} {} {} {})",
                    a.re, a.im, b.re, b.im, c.re, c.im,
                );
            }
        }
        _ => unreachable!("write_definition routes only free objects here"),
    }
}

fn write_polygon(output: &mut String, label: &Label, definition: &ObjectDefinition) {
    match definition {
        ObjectDefinition::TranslatedPolygon { polygon, dx, dy } => {
            let _ = write!(output, " (translated_polygon {label} {polygon} {dx} {dy})");
        }
        ObjectDefinition::PolygonArea { polygon } => {
            let _ = write!(output, " (polygon_area {label} {polygon})");
        }
        ObjectDefinition::RegularPolygon {
            first,
            second,
            sides,
        } => {
            let _ = write!(
                output,
                " (regular_polygon {label} {first} {second} {sides})",
            );
        }
        ObjectDefinition::RegularPolygonVertex { polygon, index } => {
            let _ = write!(
                output,
                " (regular_polygon_vertex {label} {polygon} {index})",
            );
        }
        ObjectDefinition::FilledPolygon { vertices } => {
            let _ = write!(output, " (filled_polygon {label}");
            for vertex in vertices {
                let _ = write!(output, " {vertex}");
            }
            output.push(')');
        }
        _ => unreachable!("write_definition routes only polygons here"),
    }
}

fn write_special(output: &mut String, label: &Label, definition: &ObjectDefinition) {
    match definition {
        ObjectDefinition::Transformed { object, transform } => {
            let _ = write!(output, " (transformed {label} {object} ");
            write_transform(output, transform);
            output.push(')');
        }
        ObjectDefinition::RemainingIntersection {
            first,
            second,
            excluded,
            index,
        } => {
            let _ = write!(
                output,
                " (intersection_remaining {label} {first} {second} {index}",
            );
            for excluded in excluded {
                let _ = write!(output, " {excluded}");
            }
            output.push(')');
        }
        ObjectDefinition::PointOnLocus { locus, parameter } => {
            write_point_on_locus(output, label, locus, parameter);
        }
        ObjectDefinition::LineAngleBisector {
            group,
            peer,
            first,
            second,
            branch,
        } if group == label && matches!(branch, geodesic_core::LineAngleBisectorBranch::Sum) => {
            let _ = write!(
                output,
                " (line_angle_bisectors {label} {peer} {first} {second})",
            );
        }
        ObjectDefinition::LineAngleBisector { .. } => {}
        _ => unreachable!("write_definition routes only special forms here"),
    }
}

fn write_point_on_locus(
    output: &mut String,
    label: &Label,
    locus: &Label,
    parameter: &LocusParameter,
) {
    if parameter.is_real() {
        let _ = write!(
            output,
            " (point_on_locus {label} {locus} {})",
            parameter.real_part(),
        );
    } else {
        let value = parameter.value();
        let _ = write!(
            output,
            " (point_on_locus_complex {label} {locus} {} {})",
            value.re, value.im,
        );
    }
}

fn write_circle(output: &mut String, label: &Label, definition: &ObjectDefinition) {
    match definition {
        ObjectDefinition::CircleCenterPoint { center, point } => {
            let _ = write!(output, " (circle_center_point {label} {center} {point})");
        }
        ObjectDefinition::CircleDiameter { first, second } => {
            let _ = write!(output, " (circle_diameter {label} {first} {second})");
        }
        ObjectDefinition::CircleCenterRadius { center, radius } => {
            let _ = write!(output, " (circle_center_radius {label} {center} {radius})");
        }
        ObjectDefinition::CircleThreePoints {
            first,
            second,
            third,
        } => {
            let _ = write!(
                output,
                " (circle_three_points {label} {first} {second} {third})",
            );
        }
        _ => unreachable!("write_definition routes only circles here"),
    }
}

fn write_conic(output: &mut String, label: &Label, definition: &ObjectDefinition) {
    match definition {
        ObjectDefinition::ConicFivePoints {
            first,
            second,
            third,
            fourth,
            fifth,
        } => {
            let _ = write!(
                output,
                " (conic_five_points {label} {first} {second} {third} {fourth} {fifth})",
            );
        }
        ObjectDefinition::EllipseFociPoint {
            first_focus,
            second_focus,
            point,
        } => {
            let _ = write!(
                output,
                " (ellipse {label} {first_focus} {second_focus} {point})",
            );
        }
        ObjectDefinition::HyperbolaFociPoint {
            first_focus,
            second_focus,
            point,
        } => {
            let _ = write!(
                output,
                " (hyperbola {label} {first_focus} {second_focus} {point})",
            );
        }
        ObjectDefinition::ParabolaFocusDirectrix { focus, directrix } => {
            let _ = write!(output, " (parabola {label} {focus} {directrix})");
        }
        ObjectDefinition::ConicCenter { conic } => {
            let _ = write!(output, " (center {label} {conic})");
        }
        _ => unreachable!("write_definition routes only conics here"),
    }
}

fn write_arc(output: &mut String, label: &Label, definition: &ObjectDefinition) {
    match definition {
        ObjectDefinition::CircularArc { center, start, end } => {
            let _ = write!(output, " (circular_arc {label} {center} {start} {end})");
        }
        ObjectDefinition::CircularSector { center, start, end } => {
            let _ = write!(output, " (circular_sector {label} {center} {start} {end})");
        }
        ObjectDefinition::Semicircle { start, end } => {
            let _ = write!(output, " (semicircle {label} {start} {end})");
        }
        _ => unreachable!("write_definition routes only curves here"),
    }
}

fn write_relation(output: &mut String, label: &Label, definition: &ObjectDefinition) {
    match definition {
        ObjectDefinition::LineThrough { first, second } => {
            let _ = write!(output, " (line_through {label} {first} {second})");
        }
        ObjectDefinition::Intersection {
            first,
            second,
            branch,
        } => {
            let _ = write!(output, " (intersection {label} {first} {second} {branch})");
        }
        ObjectDefinition::ParallelThrough { point, line } => {
            let _ = write!(output, " (parallel_through {label} {point} {line})");
        }
        ObjectDefinition::PerpendicularThrough { point, line } => {
            let _ = write!(output, " (perpendicular_through {label} {point} {line})");
        }
        ObjectDefinition::PerpendicularFoot { point, line } => {
            let _ = write!(output, " (perpendicular_foot {label} {point} {line})");
        }
        ObjectDefinition::Segment { start, end } => {
            let _ = write!(output, " (segment {label} {start} {end})");
        }
        ObjectDefinition::Ray { origin, through } => {
            let _ = write!(output, " (ray {label} {origin} {through})");
        }
        ObjectDefinition::Vector { start, end } => {
            let _ = write!(output, " (vector {label} {start} {end})");
        }
        ObjectDefinition::Midpoint { first, second } => {
            let _ = write!(output, " (midpoint {label} {first} {second})");
        }
        ObjectDefinition::PerpendicularBisector { first, second } => {
            let _ = write!(output, " (perpendicular_bisector {label} {first} {second})");
        }
        ObjectDefinition::AngleBisector {
            first,
            vertex,
            second,
        } => {
            let _ = write!(
                output,
                " (angle_bisector {label} {first} {vertex} {second})",
            );
        }
        _ => unreachable!("write_definition routes only relations here"),
    }
}
