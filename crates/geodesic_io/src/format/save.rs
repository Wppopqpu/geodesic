use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt::Write;

use geodesic_core::{Construction, Label, LocusParameter, ObjectDefinition};
use geodesic_document::{Project, ProjectError};

use crate::SCHEMA_VERSION;

use super::metadata::{write_annotations, write_scripts, write_styles};
use super::transform::write_transform;

/// Serializes a project into canonical deterministic S-expression text.
///
/// # Errors
///
/// Returns [`ProjectError::Invalid`] when the construction's definitions cannot
/// be put in dependency order, because of a dependency cycle or a reference to
/// a label which is not in the construction.
pub fn save(project: &Project) -> Result<String, ProjectError> {
    let should_migrate = project
        .construction
        .intersection_branch_views()
        .any(|(_, _, views)| {
            views.into_iter().flatten().any(|order| {
                order
                    .iter()
                    .enumerate()
                    .any(|(slot, saved_slot)| slot != *saved_slot)
            })
        });
    let mut project = Cow::Borrowed(project);
    if should_migrate {
        let _ = project.to_mut().construction.migrate_intersection_views();
    }
    let mut output = format!("(geodesic {SCHEMA_VERSION}");
    write_definitions(&mut output, &project)?;
    write_intersection_states(&mut output, &project);
    write_point_tangent_states(&mut output, &project);
    write_common_tangent_states(&mut output, &project);
    write_scripts(&mut output, &project);
    write_styles(&mut output, &project);
    write_annotations(&mut output, &project);
    output.push(')');
    Ok(pretty_document(&output))
}

fn write_intersection_states(output: &mut String, project: &Project) {
    for (first, second, anchors) in project.construction.intersection_branch_states() {
        let _ = write!(output, " (intersection_state {first} {second}");
        for anchor in anchors {
            if let Some(point) = anchor {
                write_anchor(output, *point);
            } else {
                output.push_str(" none");
            }
        }
        output.push(')');
    }
}

fn write_common_tangent_states(output: &mut String, project: &Project) {
    for (first, second, anchors) in project.construction.common_tangent_branch_states() {
        let _ = write!(output, " (common_tangent_state {first} {second}");
        for anchor in anchors {
            write_common_tangent_slot(output, *anchor);
        }
        output.push(')');
    }
}

fn write_point_tangent_states(output: &mut String, project: &Project) {
    for (point, conic, anchors) in project.construction.point_tangent_branch_states() {
        let _ = write!(output, " (point_tangent_state {point} {conic}");
        for anchor in anchors {
            if let Some(point) = anchor {
                write_anchor(output, *point);
            } else {
                output.push_str(" none");
            }
        }
        output.push(')');
    }
}

fn write_common_tangent_slot(output: &mut String, anchor: Option<geodesic_core::ProjectivePoint>) {
    output.push_str(" (slot");
    if let Some(point) = anchor {
        write_anchor(output, point);
    } else {
        output.push_str(" none");
    }
    output.push(')');
}

fn write_anchor(output: &mut String, point: geodesic_core::ProjectivePoint) {
    let [x, y, z] = point
        .normalized_coordinates()
        .unwrap_or_else(|| point.coordinates());
    let canonical = |value: f64| {
        let value = (value * 1e15).round() / 1e15;
        if value == 0.0 { 0.0 } else { value }
    };
    let _ = write!(
        output,
        " (point {} {} {} {} {} {})",
        canonical(x.re),
        canonical(x.im),
        canonical(y.re),
        canonical(y.im),
        canonical(z.re),
        canonical(z.im),
    );
}

/// Writes every definition at most once, in dependency order.
fn write_definitions(output: &mut String, project: &Project) -> Result<(), ProjectError> {
    let definitions: Vec<_> = project.construction.definitions().collect();
    let dependencies: Vec<_> = definitions
        .iter()
        .map(|(label, definition)| ((*label).clone(), definition_dependencies(definition)))
        .collect();
    for index in order_definitions(&dependencies, &project.construction)? {
        let (label, definition) = definitions[index];
        write_definition(output, label, definition);
    }
    Ok(())
}

/// Orders definitions so every serialized dependency precedes its dependent.
///
/// Repeatedly writes the ready definitions in declaration order. A whole pass
/// may unlock later definitions which then also become ready in that pass, so
/// the result matches the historical save order exactly. Construction-provided
/// built-ins are already available and are not serialized.
fn order_definitions(
    dependencies: &[(Label, BTreeSet<Label>)],
    construction: &Construction,
) -> Result<Vec<usize>, ProjectError> {
    let mut written: BTreeSet<_> = dependencies
        .iter()
        .flat_map(|(_, required)| required)
        .filter(|dependency| construction.is_builtin(dependency))
        .cloned()
        .collect();
    let mut order = Vec::with_capacity(dependencies.len());
    while order.len() < dependencies.len() {
        let mut progressed = false;
        for (index, (label, required)) in dependencies.iter().enumerate() {
            if !written.contains(label) && required.is_subset(&written) {
                order.push(index);
                written.insert(label.clone());
                progressed = true;
            }
        }
        if !progressed {
            return Err(ProjectError::Invalid(format!(
                "cannot order definitions: {}",
                blocked_definitions(dependencies, &written),
            )));
        }
    }
    Ok(order)
}

/// Describes every unwritten definition and what it is still waiting for.
fn blocked_definitions(
    dependencies: &[(Label, BTreeSet<Label>)],
    written: &BTreeSet<Label>,
) -> String {
    let known: BTreeSet<&Label> = dependencies.iter().map(|(label, _)| label).collect();
    dependencies
        .iter()
        .filter(|(label, _)| !written.contains(label))
        .map(|(label, required)| {
            let waiting = required
                .iter()
                .filter(|dependency| !written.contains(*dependency))
                .map(|dependency| {
                    if known.contains(dependency) {
                        format!("`{dependency}`")
                    } else {
                        format!("`{dependency}` (not in the construction)")
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("`{label}` waits for {waiting}")
        })
        .collect::<Vec<_>>()
        .join("; ")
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

/// Every label a definition directly depends on.
fn definition_dependencies(definition: &ObjectDefinition) -> BTreeSet<Label> {
    match definition {
        ObjectDefinition::FreePoint(_) | ObjectDefinition::FreeLine(_) => BTreeSet::new(),
        ObjectDefinition::FilledPolygon { .. }
        | ObjectDefinition::PolygonArea { .. }
        | ObjectDefinition::TranslatedPolygon { .. }
        | ObjectDefinition::RegularPolygon { .. }
        | ObjectDefinition::RegularPolygonVertex { .. } => polygon_dependencies(definition),
        ObjectDefinition::LineThrough { .. }
        | ObjectDefinition::Intersection { .. }
        | ObjectDefinition::Segment { .. }
        | ObjectDefinition::Vector { .. }
        | ObjectDefinition::Midpoint { .. }
        | ObjectDefinition::TriangleCenter { .. }
        | ObjectDefinition::EtcCenter { .. }
        | ObjectDefinition::PerpendicularBisector { .. }
        | ObjectDefinition::AngleBisector { .. }
        | ObjectDefinition::LineAngleBisector { .. }
        | ObjectDefinition::ParallelThrough { .. }
        | ObjectDefinition::PerpendicularThrough { .. }
        | ObjectDefinition::PerpendicularFoot { .. }
        | ObjectDefinition::Ray { .. }
        | ObjectDefinition::PointOnLocus { .. } => straight_dependencies(definition),
        ObjectDefinition::CircleCenterPoint { .. }
        | ObjectDefinition::CircleDiameter { .. }
        | ObjectDefinition::CircleCenterRadius { .. }
        | ObjectDefinition::CircleThreePoints { .. }
        | ObjectDefinition::ConicFivePoints { .. }
        | ObjectDefinition::EllipseFociPoint { .. }
        | ObjectDefinition::HyperbolaFociPoint { .. }
        | ObjectDefinition::ParabolaFocusDirectrix { .. }
        | ObjectDefinition::ConicCenter { .. }
        | ObjectDefinition::PoleFromLine { .. }
        | ObjectDefinition::PolarFromPoint { .. }
        | ObjectDefinition::PolarConic { .. }
        | ObjectDefinition::TangentAtPoint { .. }
        | ObjectDefinition::TangentPoint { .. }
        | ObjectDefinition::TangentFromPoint { .. }
        | ObjectDefinition::CommonTangent { .. } => conic_dependencies(definition),
        ObjectDefinition::CircularArc { .. }
        | ObjectDefinition::CircularSector { .. }
        | ObjectDefinition::Semicircle { .. } => curve_dependencies(definition),
        ObjectDefinition::RemainingIntersection { .. }
        | ObjectDefinition::RemainingTangentFromPoint { .. }
        | ObjectDefinition::RemainingCommonTangent { .. }
        | ObjectDefinition::Transformed { .. } => compound_dependencies(definition),
    }
}

fn polygon_dependencies(definition: &ObjectDefinition) -> BTreeSet<Label> {
    match definition {
        ObjectDefinition::FilledPolygon { vertices } => vertices.iter().cloned().collect(),
        ObjectDefinition::PolygonArea { polygon }
        | ObjectDefinition::TranslatedPolygon { polygon, .. }
        | ObjectDefinition::RegularPolygonVertex { polygon, .. } => label_set(&[polygon]),
        ObjectDefinition::RegularPolygon { first, second, .. } => label_set(&[first, second]),
        _ => unreachable!("definition_dependencies routes only polygons here"),
    }
}

fn straight_dependencies(definition: &ObjectDefinition) -> BTreeSet<Label> {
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
        | ObjectDefinition::LineAngleBisector { first, second, .. } => label_set(&[first, second]),
        ObjectDefinition::ParallelThrough { point, line }
        | ObjectDefinition::PerpendicularThrough { point, line }
        | ObjectDefinition::PerpendicularFoot { point, line } => label_set(&[point, line]),
        ObjectDefinition::Ray { origin, through } => label_set(&[origin, through]),
        ObjectDefinition::TriangleCenter {
            first,
            second,
            third,
            ..
        }
        | ObjectDefinition::EtcCenter {
            first,
            second,
            third,
            ..
        } => label_set(&[first, second, third]),
        ObjectDefinition::PointOnLocus { locus, .. } => label_set(&[locus]),
        ObjectDefinition::AngleBisector {
            first,
            vertex,
            second,
        } => label_set(&[first, vertex, second]),
        _ => unreachable!("definition_dependencies routes only straight objects here"),
    }
}

fn conic_dependencies(definition: &ObjectDefinition) -> BTreeSet<Label> {
    match definition {
        ObjectDefinition::CircleCenterPoint { center, point } => label_set(&[center, point]),
        ObjectDefinition::CircleDiameter { first, second }
        | ObjectDefinition::CommonTangent { first, second, .. } => label_set(&[first, second]),
        ObjectDefinition::CircleCenterRadius { center, .. } => label_set(&[center]),
        ObjectDefinition::CircleThreePoints {
            first,
            second,
            third,
        } => label_set(&[first, second, third]),
        ObjectDefinition::ConicFivePoints {
            first,
            second,
            third,
            fourth,
            fifth,
        } => label_set(&[first, second, third, fourth, fifth]),
        ObjectDefinition::EllipseFociPoint {
            first_focus,
            second_focus,
            point,
        }
        | ObjectDefinition::HyperbolaFociPoint {
            first_focus,
            second_focus,
            point,
        } => label_set(&[first_focus, second_focus, point]),
        ObjectDefinition::ParabolaFocusDirectrix { focus, directrix } => {
            label_set(&[focus, directrix])
        }
        ObjectDefinition::ConicCenter { conic } => label_set(&[conic]),
        ObjectDefinition::PoleFromLine { line, conic }
        | ObjectDefinition::TangentPoint {
            tangent: line,
            conic,
        } => label_set(&[line, conic]),
        ObjectDefinition::PolarFromPoint { point, conic }
        | ObjectDefinition::TangentAtPoint { point, conic }
        | ObjectDefinition::TangentFromPoint { point, conic, .. } => label_set(&[point, conic]),
        ObjectDefinition::PolarConic {
            reference, target, ..
        } => label_set(&[reference, target]),
        _ => unreachable!("definition_dependencies routes only conics here"),
    }
}

fn curve_dependencies(definition: &ObjectDefinition) -> BTreeSet<Label> {
    match definition {
        ObjectDefinition::CircularArc { center, start, end }
        | ObjectDefinition::CircularSector { center, start, end } => {
            label_set(&[center, start, end])
        }
        ObjectDefinition::Semicircle { start, end } => label_set(&[start, end]),
        _ => unreachable!("definition_dependencies routes only curves here"),
    }
}

fn compound_dependencies(definition: &ObjectDefinition) -> BTreeSet<Label> {
    match definition {
        ObjectDefinition::RemainingIntersection {
            first,
            second,
            excluded,
            ..
        }
        | ObjectDefinition::RemainingCommonTangent {
            first,
            second,
            excluded,
            ..
        } => {
            let mut dependencies = label_set(&[first, second]);
            dependencies.extend(excluded.iter().cloned());
            dependencies
        }
        ObjectDefinition::RemainingTangentFromPoint {
            point,
            conic,
            excluded,
            ..
        } => {
            let mut dependencies = label_set(&[point, conic]);
            dependencies.extend(excluded.iter().cloned());
            dependencies
        }
        ObjectDefinition::Transformed { object, transform } => {
            let mut dependencies = label_set(&[object]);
            dependencies.extend(transform.dependencies().into_iter().cloned());
            dependencies
        }
        _ => unreachable!("definition_dependencies routes only compound objects here"),
    }
}

/// Collects labels into an owned dependency set.
fn label_set(labels: &[&Label]) -> BTreeSet<Label> {
    labels.iter().map(|label| (*label).clone()).collect()
}

fn write_definition(output: &mut String, label: &Label, definition: &ObjectDefinition) {
    match definition {
        ObjectDefinition::FreePoint(_) | ObjectDefinition::FreeLine(_) => {
            write_free_object(output, label, definition);
        }
        ObjectDefinition::TriangleCenter { .. } => write_triangle_center(output, label, definition),
        ObjectDefinition::EtcCenter { .. } => write_etc_center(output, label, definition),
        ObjectDefinition::FilledPolygon { .. }
        | ObjectDefinition::TranslatedPolygon { .. }
        | ObjectDefinition::PolygonArea { .. }
        | ObjectDefinition::RegularPolygon { .. }
        | ObjectDefinition::RegularPolygonVertex { .. } => {
            write_polygon(output, label, definition);
        }
        ObjectDefinition::Transformed { .. }
        | ObjectDefinition::RemainingIntersection { .. }
        | ObjectDefinition::RemainingTangentFromPoint { .. }
        | ObjectDefinition::RemainingCommonTangent { .. }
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
        | ObjectDefinition::ConicCenter { .. }
        | ObjectDefinition::PoleFromLine { .. }
        | ObjectDefinition::PolarFromPoint { .. }
        | ObjectDefinition::PolarConic { .. }
        | ObjectDefinition::TangentAtPoint { .. }
        | ObjectDefinition::TangentPoint { .. } => write_conic(output, label, definition),
        ObjectDefinition::CircularArc { .. }
        | ObjectDefinition::CircularSector { .. }
        | ObjectDefinition::Semicircle { .. } => write_arc(output, label, definition),
        _ => write_relation(output, label, definition),
    }
}

fn write_etc_center(output: &mut String, label: &Label, definition: &ObjectDefinition) {
    let ObjectDefinition::EtcCenter {
        id,
        first,
        second,
        third,
        mode,
    } = definition
    else {
        unreachable!("write_definition routes only ETC centers here");
    };
    if *mode == geodesic_core::Extraversion::Central {
        let _ = write!(
            output,
            " (etc_center {label} {id} {first} {second} {third})",
        );
    } else {
        let _ = write!(
            output,
            " (etc_center_extraversion {label} {id} {first} {second} {third} {})",
            mode.as_str(),
        );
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

#[cfg_attr(
    dylint_lib = "perfectionist",
    expect(
        perfectionist::overly_long_function,
        reason = "Special forms share one deterministic serializer dispatch."
    )
)]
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
        ObjectDefinition::RemainingTangentFromPoint {
            point,
            conic,
            excluded,
            index,
        } => {
            let _ = write!(
                output,
                " (tangent_remaining {label} {point} {conic} {index}",
            );
            for excluded in excluded {
                let _ = write!(output, " {excluded}");
            }
            output.push(')');
        }
        ObjectDefinition::RemainingCommonTangent {
            first,
            second,
            excluded,
            index,
        } => {
            let _ = write!(
                output,
                " (common_tangent_remaining {label} {first} {second} {index}",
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
        ObjectDefinition::PoleFromLine { .. }
        | ObjectDefinition::PolarFromPoint { .. }
        | ObjectDefinition::PolarConic { .. }
        | ObjectDefinition::TangentAtPoint { .. }
        | ObjectDefinition::TangentPoint { .. } => write_duality(output, label, definition),
        _ => unreachable!("write_definition routes only conics here"),
    }
}

fn write_duality(output: &mut String, label: &Label, definition: &ObjectDefinition) {
    match definition {
        ObjectDefinition::PoleFromLine { line, conic } => {
            let _ = write!(output, " (pole {label} {line} {conic})");
        }
        ObjectDefinition::PolarFromPoint { point, conic } => {
            let _ = write!(output, " (polar {label} {point} {conic})");
        }
        ObjectDefinition::PolarConic {
            reference,
            target,
            mode,
        } => {
            let _ = write!(
                output,
                " (polar_conic {label} {reference} {target} {})",
                mode.as_str(),
            );
        }
        ObjectDefinition::TangentAtPoint { point, conic } => {
            let _ = write!(output, " (tangent_at_point {label} {point} {conic})");
        }
        ObjectDefinition::TangentPoint { tangent, conic } => {
            let _ = write!(output, " (tangent_point {label} {tangent} {conic})");
        }
        _ => unreachable!("write_duality routes only dual definitions"),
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
        ObjectDefinition::TangentFromPoint {
            point,
            conic,
            index,
        } => {
            let _ = write!(output, " (tangent {label} {point} {conic} {index})");
        }
        ObjectDefinition::CommonTangent {
            first,
            second,
            index,
        } => {
            let _ = write!(output, " (common_tangent {label} {first} {second} {index})");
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
        definition @ (ObjectDefinition::Segment { .. }
        | ObjectDefinition::Ray { .. }
        | ObjectDefinition::Vector { .. }
        | ObjectDefinition::Midpoint { .. }
        | ObjectDefinition::PerpendicularBisector { .. }
        | ObjectDefinition::AngleBisector { .. }) => {
            write_bounded_relation(output, label, definition);
        }
        _ => unreachable!("write_definition routes only relations here"),
    }
}

fn write_bounded_relation(output: &mut String, label: &Label, definition: &ObjectDefinition) {
    match definition {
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
        _ => unreachable!("write_bounded_relation routes only bounded relations"),
    }
}

fn write_triangle_center(output: &mut String, label: &Label, definition: &ObjectDefinition) {
    let ObjectDefinition::TriangleCenter {
        first,
        second,
        third,
        weights,
    } = definition
    else {
        unreachable!("write_triangle_center receives only triangle centers");
    };
    let [u, v, w] = weights;
    let _ = write!(
        output,
        " (triangle_center {label} {first} {second} {third} {u} {v} {w})",
    );
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use geodesic_core::{Construction, Label};
    use geodesic_document::ProjectError;

    use super::order_definitions;

    fn label(name: &str) -> Label {
        Label::parse(name).expect("label")
    }

    fn node(name: &str, dependencies: &[&str]) -> (Label, BTreeSet<Label>) {
        (
            label(name),
            dependencies.iter().map(|name| label(name)).collect(),
        )
    }

    #[test]
    fn orders_dependencies_before_dependents_in_declaration_order() {
        let nodes = vec![node("A", &["Z"]), node("B", &[]), node("Z", &[])];
        assert_eq!(
            order_definitions(&nodes, &Construction::new()).expect("ordered"),
            vec![1, 2, 0],
        );
    }

    #[test]
    fn orders_builtin_dependencies_without_writing_them() {
        let nodes = vec![
            node("A", &["builtin::I", "Z"]),
            node("B", &["builtin::infinity_line"]),
            node("Z", &[]),
        ];
        assert_eq!(
            order_definitions(&nodes, &Construction::new()).expect("ordered"),
            vec![1, 2, 0],
        );
    }

    #[test]
    fn unorderable_definitions_report_labels_and_their_dependencies() {
        let nodes = vec![
            node("A", &["B"]),
            node("B", &["A"]),
            node("C", &["missing"]),
            node("D", &["builtin::missing"]),
        ];
        let error =
            order_definitions(&nodes, &Construction::new()).expect_err("cyclic definitions");
        assert!(matches!(error, ProjectError::Invalid(_)));
        let message = error.to_string();
        assert!(message.contains("`A` waits for `B`"), "{message}");
        assert!(message.contains("`B` waits for `A`"), "{message}");
        assert!(
            message.contains("`C` waits for `missing` (not in the construction)"),
            "{message}",
        );
        assert!(
            message.contains("`D` waits for `builtin::missing` (not in the construction)"),
            "{message}",
        );
    }
}
