use crate::SCHEMA_VERSION;
use geodesic_core::{
    GeoCommand, Label, LocusParameter, ObjectDefinition, ProjectiveLine, ProjectivePoint,
    TransformDefinition,
};
use geodesic_document::{
    CanvasSettings, LinePattern, MarkKey, MarkKind, ObjectStyle, PointShape, Project, ProjectError,
    Script, StyleBinding, StyleCategory, validate_marks, validate_style_references,
    validate_visibility,
};
use std::collections::BTreeSet;
use std::fmt::Write;

/// Serializes a project into canonical deterministic S-expression text.
#[must_use]
pub fn save(project: &Project) -> String {
    let mut output = format!("(geodesic {SCHEMA_VERSION}");
    let definitions: Vec<_> = project.construction.definitions().collect();
    let mut written = BTreeSet::new();
    while written.len() < definitions.len() {
        let mut progressed = false;
        for (label, definition) in &definitions {
            if !written.contains(*label) && dependencies_written(definition, &written) {
                write_definition(&mut output, label, definition);
                written.insert((*label).clone());
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }
    for script in &project.scripts {
        let escaped = script.source.replace('\\', r"\\").replace('"', r#"\""#);
        let event = script.event.replace('\\', r"\\").replace('"', r#"\""#);
        let _ = write!(output, r#" (script "{event}" "{escaped}")"#);
    }
    for (label, binding) in &project.object_styles {
        write_style_binding(&mut output, "style", label, binding);
    }
    for (label, binding) in &project.style_presets {
        write_style_binding(&mut output, "style_preset", label, binding);
    }
    for (category, preset) in &project.category_presets {
        let category = match category {
            StyleCategory::Point => "point",
            StyleCategory::Line => "line",
            StyleCategory::Conic => "conic",
            StyleCategory::Polygon => "polygon",
        };
        let _ = write!(output, " (style_category {category} {preset})");
    }
    for (label, caption) in &project.captions {
        let escaped = caption.replace('\\', r"\\").replace('"', r#"\""#);
        let _ = write!(output, r#" (caption {label} "{escaped}")"#);
    }
    let exists = |label: &geodesic_core::Label| project.construction.contains_label(label);
    for (key, kind) in &project.marks {
        if !exists(&key.track) || !exists(&key.point) {
            continue;
        }
        let kind = match kind {
            MarkKind::Ordinary => "",
            MarkKind::Trivial => " trivial",
            MarkKind::Ignored => " ignored",
        };
        let _ = write!(output, " (mark {} {}{kind})", key.track, key.point);
    }
    for label in &project.hidden {
        if !exists(label) {
            continue;
        }
        let _ = write!(output, " (hide {label})");
    }
    if project.canvas != CanvasSettings::default() {
        let state = |shown: bool| if shown { "on" } else { "off" };
        let _ = write!(
            output,
            " (canvas grid {} axes {})",
            state(project.canvas.grid),
            state(project.canvas.axes),
        );
    }
    output.push(')');
    pretty_document(&output)
}

fn pretty_document(document: &str) -> String {
    let mut forms = Vec::new();
    let mut depth = 0_usize;
    let mut string = false;
    let mut escaped = false;
    let mut form_start = None;
    for (index, character) in document.char_indices() {
        if string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                string = false;
            }
            continue;
        }
        match character {
            '"' => string = true,
            '(' => {
                if depth == 1 {
                    form_start = Some(index);
                }
                depth += 1;
            }
            ')' => {
                depth -= 1;
                if depth == 1
                    && let Some(start) = form_start.take()
                {
                    forms.push(&document[start..=index]);
                }
            }
            _ => {}
        }
    }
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

/// Parses data only; it never evaluates project scripts.
///
/// # Errors
/// Returns a detailed schema or construction validation error.
pub fn load(source: &str) -> Result<Project, ProjectError> {
    let value = lexpr::from_str(source)
        .map_err(|error| error.to_string())
        .map_err(ProjectError::Invalid)?;
    let root = list(&value, "document")?;
    if root.len() < 2 || symbol(&root[0])? != "geodesic" {
        return Err(ProjectError::Invalid(
            "expected a `(geodesic <version> ...)` document".into(),
        ));
    }
    let version = integer(&root[1])?;
    if !(1..=i64::from(SCHEMA_VERSION)).contains(&version) {
        return Err(ProjectError::Invalid("unsupported schema version".into()));
    }
    let mut project = Project::default();
    for form in &root[2..] {
        load_form(&mut project, list(form, "project form")?.as_slice())?;
    }
    validate_style_references(&project)?;
    validate_marks(&project)?;
    validate_visibility(&project)?;
    Ok(project)
}

#[allow(
    clippy::too_many_lines,
    reason = "The versioned data grammar is deliberately kept in one exhaustive dispatch."
)]
fn load_form(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    let head = form
        .first()
        .ok_or_else(|| ProjectError::Invalid("empty project form".into()))?;
    match symbol(head)? {
        "point" => project.construction.apply(GeoCommand::AddPoint {
            label: parse_label(form, 1)?,
            point: ProjectivePoint::real_affine(number(form, 2)?, number(form, 3)?),
        })?,
        "point_complex" => project.construction.apply(GeoCommand::AddPoint {
            label: parse_label(form, 1)?,
            point: ProjectivePoint::new(
                num_complex::Complex64::new(number(form, 2)?, number(form, 3)?),
                num_complex::Complex64::new(number(form, 4)?, number(form, 5)?),
                num_complex::Complex64::new(number(form, 6)?, number(form, 7)?),
            )
            .map_err(|error| error.to_string())
            .map_err(ProjectError::Invalid)?,
        })?,
        "line" => project.construction.apply(GeoCommand::AddLine {
            label: parse_label(form, 1)?,
            line: ProjectiveLine::new(
                number(form, 2)?.into(),
                number(form, 3)?.into(),
                number(form, 4)?.into(),
            )
            .map_err(|error| error.to_string())
            .map_err(ProjectError::Invalid)?,
        })?,
        "line_complex" => project.construction.apply(GeoCommand::AddLine {
            label: parse_label(form, 1)?,
            line: ProjectiveLine::new(
                num_complex::Complex64::new(number(form, 2)?, number(form, 3)?),
                num_complex::Complex64::new(number(form, 4)?, number(form, 5)?),
                num_complex::Complex64::new(number(form, 6)?, number(form, 7)?),
            )
            .map_err(|error| error.to_string())
            .map_err(ProjectError::Invalid)?,
        })?,
        "line_through" => project.construction.apply(GeoCommand::AddLineThrough {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
        })?,
        "intersection" => {
            let branch = match form.get(4) {
                Some(value) => u32::try_from(integer(value)?).map_err(|_| {
                    ProjectError::Invalid("intersection branch must be a positive integer".into())
                })?,
                None => 1,
            };
            project.construction.apply(GeoCommand::AddIntersection {
                label: parse_label(form, 1)?,
                first: parse_label(form, 2)?,
                second: parse_label(form, 3)?,
                branch,
            })?;
        }
        "intersection_remaining" => {
            let index = u32::try_from(integer(form.get(4).ok_or_else(|| {
                ProjectError::Invalid("intersection_remaining requires an index".into())
            })?)?)
            .map_err(|_| {
                ProjectError::Invalid(
                    "intersection_remaining index must be a positive integer".into(),
                )
            })?;
            let excluded = form[5..]
                .iter()
                .map(|value| {
                    Label::parse(symbol(value)?)
                        .map_err(|error| error.to_string())
                        .map_err(ProjectError::Invalid)
                })
                .collect::<Result<Vec<_>, _>>()?;
            project
                .construction
                .apply(GeoCommand::AddRemainingIntersection {
                    label: parse_label(form, 1)?,
                    first: parse_label(form, 2)?,
                    second: parse_label(form, 3)?,
                    excluded,
                    index,
                })?;
        }
        "parallel_through" => project.construction.apply(GeoCommand::AddParallelThrough {
            label: parse_label(form, 1)?,
            point: parse_label(form, 2)?,
            line: parse_label(form, 3)?,
        })?,
        "perpendicular_through" => {
            project
                .construction
                .apply(GeoCommand::AddPerpendicularThrough {
                    label: parse_label(form, 1)?,
                    point: parse_label(form, 2)?,
                    line: parse_label(form, 3)?,
                })?;
        }
        "segment" => project.construction.apply(GeoCommand::AddSegment {
            label: parse_label(form, 1)?,
            start: parse_label(form, 2)?,
            end: parse_label(form, 3)?,
        })?,
        "ray" => project.construction.apply(GeoCommand::AddRay {
            label: parse_label(form, 1)?,
            origin: parse_label(form, 2)?,
            through: parse_label(form, 3)?,
        })?,
        "vector" => project.construction.apply(GeoCommand::AddVector {
            label: parse_label(form, 1)?,
            start: parse_label(form, 2)?,
            end: parse_label(form, 3)?,
        })?,
        "midpoint" => project.construction.apply(GeoCommand::AddMidpoint {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
        })?,
        "perpendicular_bisector" => {
            project
                .construction
                .apply(GeoCommand::AddPerpendicularBisector {
                    label: parse_label(form, 1)?,
                    first: parse_label(form, 2)?,
                    second: parse_label(form, 3)?,
                })?;
        }
        "angle_bisector" => project.construction.apply(GeoCommand::AddAngleBisector {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            vertex: parse_label(form, 3)?,
            second: parse_label(form, 4)?,
        })?,
        "line_angle_bisectors" => {
            project
                .construction
                .apply(GeoCommand::AddLineAngleBisectors {
                    first_label: parse_label(form, 1)?,
                    second_label: parse_label(form, 2)?,
                    first: parse_label(form, 3)?,
                    second: parse_label(form, 4)?,
                })?;
        }
        "point_on_locus" => project.construction.apply(GeoCommand::AddPointOnLocus {
            label: parse_label(form, 1)?,
            locus: parse_label(form, 2)?,
            parameter: LocusParameter::real(number(form, 3)?),
        })?,
        "point_on_locus_complex" => project.construction.apply(GeoCommand::AddPointOnLocus {
            label: parse_label(form, 1)?,
            locus: parse_label(form, 2)?,
            parameter: LocusParameter::complex(number(form, 3)?, number(form, 4)?),
        })?,
        "circle_center_point" => project
            .construction
            .apply(GeoCommand::AddCircleCenterPoint {
                label: parse_label(form, 1)?,
                center: parse_label(form, 2)?,
                point: parse_label(form, 3)?,
            })?,
        "circle_center_radius" => {
            project
                .construction
                .apply(GeoCommand::AddCircleCenterRadius {
                    label: parse_label(form, 1)?,
                    center: parse_label(form, 2)?,
                    radius: number(form, 3)?,
                })?;
        }
        "circle_three_points" => project
            .construction
            .apply(GeoCommand::AddCircleThreePoints {
                label: parse_label(form, 1)?,
                first: parse_label(form, 2)?,
                second: parse_label(form, 3)?,
                third: parse_label(form, 4)?,
            })?,
        "conic_five_points" => project.construction.apply(GeoCommand::AddConicFivePoints {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
            third: parse_label(form, 4)?,
            fourth: parse_label(form, 5)?,
            fifth: parse_label(form, 6)?,
        })?,
        "ellipse" => project
            .construction
            .apply(GeoCommand::AddEllipseFociPoint {
                label: parse_label(form, 1)?,
                first_focus: parse_label(form, 2)?,
                second_focus: parse_label(form, 3)?,
                point: parse_label(form, 4)?,
            })?,
        "hyperbola" => project
            .construction
            .apply(GeoCommand::AddHyperbolaFociPoint {
                label: parse_label(form, 1)?,
                first_focus: parse_label(form, 2)?,
                second_focus: parse_label(form, 3)?,
                point: parse_label(form, 4)?,
            })?,
        "parabola" => project
            .construction
            .apply(GeoCommand::AddParabolaFocusDirectrix {
                label: parse_label(form, 1)?,
                focus: parse_label(form, 2)?,
                directrix: parse_label(form, 3)?,
            })?,
        "center" => project.construction.apply(GeoCommand::AddConicCenter {
            label: parse_label(form, 1)?,
            conic: parse_label(form, 2)?,
        })?,
        "circular_arc" => project.construction.apply(GeoCommand::AddCircularArc {
            label: parse_label(form, 1)?,
            center: parse_label(form, 2)?,
            start: parse_label(form, 3)?,
            end: parse_label(form, 4)?,
        })?,
        "circular_sector" => project.construction.apply(GeoCommand::AddCircularSector {
            label: parse_label(form, 1)?,
            center: parse_label(form, 2)?,
            start: parse_label(form, 3)?,
            end: parse_label(form, 4)?,
        })?,
        "semicircle" => project.construction.apply(GeoCommand::AddSemicircle {
            label: parse_label(form, 1)?,
            start: parse_label(form, 2)?,
            end: parse_label(form, 3)?,
        })?,
        "filled_polygon" => project
            .construction
            .apply(GeoCommand::RestoreFilledPolygon {
                label: parse_label(form, 1)?,
                vertices: (2..form.len())
                    .map(|index| parse_label(form, index))
                    .collect::<Result<_, _>>()?,
            })?,
        "polygon_area" if form.len() == 3 => {
            project.construction.apply(GeoCommand::AddPolygonArea {
                label: parse_label(form, 1)?,
                polygon: parse_label(form, 2)?,
            })?;
        }
        "translated_polygon" if form.len() == 5 => {
            project
                .construction
                .apply(GeoCommand::AddTranslatedPolygon {
                    label: parse_label(form, 1)?,
                    polygon: parse_label(form, 2)?,
                    dx: number(form, 3)?,
                    dy: number(form, 4)?,
                })?;
        }
        "regular_polygon" if form.len() == 5 => {
            project
                .construction
                .apply(GeoCommand::RestoreRegularPolygon {
                    label: parse_label(form, 1)?,
                    first: parse_label(form, 2)?,
                    second: parse_label(form, 3)?,
                    sides: u32::try_from(integer(&form[4])?)
                        .map_err(|_| ProjectError::Invalid("invalid polygon side count".into()))?,
                })?;
        }
        "regular_polygon_vertex" if form.len() == 4 => {
            project
                .construction
                .apply(GeoCommand::AddRegularPolygonVertex {
                    label: parse_label(form, 1)?,
                    polygon: parse_label(form, 2)?,
                    index: u32::try_from(integer(&form[3])?).map_err(|_| {
                        ProjectError::Invalid("invalid polygon vertex index".into())
                    })?,
                })?;
        }
        "transformed" if form.len() == 4 => {
            project.construction.apply(GeoCommand::AddTransformed {
                label: parse_label(form, 1)?,
                object: parse_label(form, 2)?,
                transform: parse_transform(&form[3])?,
            })?;
        }
        "script" if form.len() == 3 => project.scripts.push(Script {
            event: string(&form[1])?.to_owned(),
            source: string(&form[2])?.to_owned(),
        }),
        "style" if matches!(form.len(), 5..=8) => {
            project.object_styles.insert(
                parse_label(form, 1)?,
                StyleBinding::Concrete(parse_style(form)?),
            );
        }
        "style_preset" if matches!(form.len(), 5..=8) => {
            project.style_presets.insert(
                parse_label(form, 1)?,
                StyleBinding::Concrete(parse_style(form)?),
            );
        }
        "style_use" if form.len() == 3 => {
            project.object_styles.insert(
                parse_label(form, 1)?,
                StyleBinding::Fallback(parse_label(form, 2)?),
            );
        }
        "style_preset_use" if form.len() == 3 => {
            project.style_presets.insert(
                parse_label(form, 1)?,
                StyleBinding::Fallback(parse_label(form, 2)?),
            );
        }
        "style_category" if form.len() == 3 => {
            let category = match symbol(&form[1])? {
                "point" => StyleCategory::Point,
                "line" => StyleCategory::Line,
                "conic" => StyleCategory::Conic,
                "polygon" => StyleCategory::Polygon,
                other => {
                    return Err(ProjectError::Invalid(format!(
                        "unknown style category `{other}`",
                    )));
                }
            };
            project
                .category_presets
                .insert(category, parse_label(form, 2)?);
        }
        "caption" if form.len() == 3 => {
            project
                .captions
                .insert(parse_label(form, 1)?, string(&form[2])?.to_owned());
        }
        "mark" if matches!(form.len(), 3..=4) => {
            let kind = if form.len() == 4 {
                match symbol(&form[3])? {
                    "trivial" => MarkKind::Trivial,
                    "ignored" => MarkKind::Ignored,
                    other => {
                        return Err(ProjectError::Invalid(format!(
                            "unknown mark kind `{other}`",
                        )));
                    }
                }
            } else {
                MarkKind::Ordinary
            };
            let key = MarkKey {
                track: parse_label(form, 1)?,
                point: parse_label(form, 2)?,
            };
            if project.marks.insert(key, kind).is_some() {
                return Err(ProjectError::Invalid("duplicate mark".into()));
            }
        }
        "hide" if form.len() == 2 => {
            project.hidden.insert(parse_label(form, 1)?);
        }
        "canvas" if form.len() % 2 == 1 => {
            for pair in form[1..].chunks(2) {
                let shown = match symbol(&pair[1])? {
                    "on" => true,
                    "off" => false,
                    other => {
                        return Err(ProjectError::Invalid(format!(
                            "unknown canvas setting value `{other}`",
                        )));
                    }
                };
                match symbol(&pair[0])? {
                    "grid" => project.canvas.grid = shown,
                    "axes" => project.canvas.axes = shown,
                    other => {
                        return Err(ProjectError::Invalid(format!(
                            "unknown canvas setting `{other}`",
                        )));
                    }
                }
            }
        }
        other => {
            return Err(ProjectError::Invalid(format!(
                "unknown or malformed form `{other}`",
            )));
        }
    }
    Ok(())
}

fn dependencies_written(definition: &ObjectDefinition, written: &BTreeSet<Label>) -> bool {
    match definition {
        ObjectDefinition::FreePoint(_) | ObjectDefinition::FreeLine(_) => true,
        ObjectDefinition::FilledPolygon { vertices } => {
            vertices.iter().all(|vertex| written.contains(vertex))
        }
        ObjectDefinition::PolygonArea { polygon }
        | ObjectDefinition::TranslatedPolygon { polygon, .. }
        | ObjectDefinition::RegularPolygonVertex { polygon, .. } => written.contains(polygon),
        ObjectDefinition::RegularPolygon { first, second, .. }
        | ObjectDefinition::LineThrough { first, second }
        | ObjectDefinition::Intersection { first, second, .. }
        | ObjectDefinition::LineAngleBisector { first, second, .. } => {
            written.contains(first) && written.contains(second)
        }
        ObjectDefinition::RemainingIntersection {
            first,
            second,
            excluded,
            ..
        } => {
            written.contains(first)
                && written.contains(second)
                && excluded.iter().all(|excluded| written.contains(excluded))
        }
        ObjectDefinition::PointOnLocus { locus, .. } => written.contains(locus),
        ObjectDefinition::ParallelThrough { point, line }
        | ObjectDefinition::PerpendicularThrough { point, line } => {
            written.contains(point) && written.contains(line)
        }
        ObjectDefinition::Segment { start, end }
        | ObjectDefinition::Vector { start, end }
        | ObjectDefinition::Midpoint {
            first: start,
            second: end,
        }
        | ObjectDefinition::PerpendicularBisector {
            first: start,
            second: end,
        } => written.contains(start) && written.contains(end),
        ObjectDefinition::Ray { origin, through } => {
            written.contains(origin) && written.contains(through)
        }
        ObjectDefinition::AngleBisector {
            first,
            vertex,
            second,
        } => written.contains(first) && written.contains(vertex) && written.contains(second),
        ObjectDefinition::CircleCenterPoint { center, point } => {
            written.contains(center) && written.contains(point)
        }
        ObjectDefinition::CircleCenterRadius { center, .. } => written.contains(center),
        ObjectDefinition::CircleThreePoints {
            first,
            second,
            third,
        } => written.contains(first) && written.contains(second) && written.contains(third),
        ObjectDefinition::ConicFivePoints {
            first,
            second,
            third,
            fourth,
            fifth,
        } => [first, second, third, fourth, fifth]
            .into_iter()
            .all(|point| written.contains(point)),
        ObjectDefinition::EllipseFociPoint {
            first_focus,
            second_focus,
            point,
        }
        | ObjectDefinition::HyperbolaFociPoint {
            first_focus,
            second_focus,
            point,
        } => {
            written.contains(first_focus)
                && written.contains(second_focus)
                && written.contains(point)
        }
        ObjectDefinition::ParabolaFocusDirectrix { focus, directrix } => {
            written.contains(focus) && written.contains(directrix)
        }
        ObjectDefinition::ConicCenter { conic } => written.contains(conic),
        ObjectDefinition::CircularArc { center, start, end }
        | ObjectDefinition::CircularSector { center, start, end } => {
            written.contains(center) && written.contains(start) && written.contains(end)
        }
        ObjectDefinition::Semicircle { start, end } => {
            written.contains(start) && written.contains(end)
        }
        ObjectDefinition::Transformed { object, transform } => {
            written.contains(object)
                && transform
                    .dependencies()
                    .iter()
                    .all(|dependency| written.contains(*dependency))
        }
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "The serializer keeps every public construction form in one exhaustive match."
)]
fn write_definition(output: &mut String, label: &Label, definition: &ObjectDefinition) {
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
        ObjectDefinition::Transformed { object, transform } => {
            let _ = write!(output, " (transformed {label} {object} ");
            write_transform(output, transform);
            output.push(')');
        }
        ObjectDefinition::FilledPolygon { vertices } => {
            let _ = write!(output, " (filled_polygon {label}");
            for vertex in vertices {
                let _ = write!(output, " {vertex}");
            }
            output.push(')');
        }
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
        ObjectDefinition::ParallelThrough { point, line } => {
            let _ = write!(output, " (parallel_through {label} {point} {line})");
        }
        ObjectDefinition::PerpendicularThrough { point, line } => {
            let _ = write!(output, " (perpendicular_through {label} {point} {line})");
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
        ObjectDefinition::PointOnLocus { locus, parameter } => {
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
        ObjectDefinition::CircleCenterPoint { center, point } => {
            let _ = write!(output, " (circle_center_point {label} {center} {point})");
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
        ObjectDefinition::CircularArc { center, start, end } => {
            let _ = write!(output, " (circular_arc {label} {center} {start} {end})");
        }
        ObjectDefinition::CircularSector { center, start, end } => {
            let _ = write!(output, " (circular_sector {label} {center} {start} {end})");
        }
        ObjectDefinition::Semicircle { start, end } => {
            let _ = write!(output, " (semicircle {label} {start} {end})");
        }
    }
}

fn list(value: &lexpr::Value, context: &str) -> Result<Vec<lexpr::Value>, ProjectError> {
    value
        .to_vec()
        .ok_or_else(|| ProjectError::Invalid(format!("expected list for {context}")))
}

/// Parses a nested transform form such as `(rotate center from to)`.
fn parse_transform(value: &lexpr::Value) -> Result<TransformDefinition, ProjectError> {
    let transform = list(value, "transform")?;
    let Some(head) = transform.first() else {
        return Err(ProjectError::Invalid("empty transform".into()));
    };
    let name = symbol(head)?;
    let label = |index: usize| parse_label(&transform, index);
    let definition = match name {
        "reflect_line" if transform.len() == 2 => {
            TransformDefinition::ReflectLine { axis: label(1)? }
        }
        "reflect_point" if transform.len() == 2 => {
            TransformDefinition::ReflectPoint { center: label(1)? }
        }
        "translate" if transform.len() == 3 => TransformDefinition::Translate {
            from: label(1)?,
            to: label(2)?,
        },
        "rotate" if transform.len() == 4 => TransformDefinition::Rotate {
            center: label(1)?,
            from: label(2)?,
            to: label(3)?,
        },
        "dilate" if transform.len() == 4 => TransformDefinition::Dilate {
            center: label(1)?,
            from: label(2)?,
            to: label(3)?,
        },
        "rotate_pairs" if transform.len() == 5 => TransformDefinition::RotatePairs {
            first: label(1)?,
            first_image: label(2)?,
            second: label(3)?,
            second_image: label(4)?,
        },
        other => {
            return Err(ProjectError::Invalid(format!(
                "unknown or malformed transform `{other}`",
            )));
        }
    };
    Ok(definition)
}

/// Writes the nested transform form read by [`parse_transform`].
fn write_transform(output: &mut String, transform: &TransformDefinition) {
    match transform {
        TransformDefinition::ReflectLine { axis } => {
            let _ = write!(output, "(reflect_line {axis})");
        }
        TransformDefinition::ReflectPoint { center } => {
            let _ = write!(output, "(reflect_point {center})");
        }
        TransformDefinition::Translate { from, to } => {
            let _ = write!(output, "(translate {from} {to})");
        }
        TransformDefinition::Rotate { center, from, to } => {
            let _ = write!(output, "(rotate {center} {from} {to})");
        }
        TransformDefinition::Dilate { center, from, to } => {
            let _ = write!(output, "(dilate {center} {from} {to})");
        }
        TransformDefinition::RotatePairs {
            first,
            first_image,
            second,
            second_image,
        } => {
            let _ = write!(
                output,
                "(rotate_pairs {first} {first_image} {second} {second_image})",
            );
        }
    }
}
fn symbol(value: &lexpr::Value) -> Result<&str, ProjectError> {
    value
        .as_symbol()
        .ok_or_else(|| ProjectError::Invalid("expected symbol".into()))
}
fn string(value: &lexpr::Value) -> Result<&str, ProjectError> {
    value
        .as_str()
        .ok_or_else(|| ProjectError::Invalid("expected string".into()))
}
fn integer(value: &lexpr::Value) -> Result<i64, ProjectError> {
    value
        .as_i64()
        .ok_or_else(|| ProjectError::Invalid("expected integer".into()))
}
fn number(form: &[lexpr::Value], index: usize) -> Result<f64, ProjectError> {
    form.get(index)
        .and_then(lexpr::Value::as_f64)
        .filter(|value| value.is_finite())
        .ok_or_else(|| ProjectError::Number(index.to_string()))
}
fn parse_label(form: &[lexpr::Value], index: usize) -> Result<Label, ProjectError> {
    let value = form
        .get(index)
        .ok_or_else(|| ProjectError::Invalid("missing label".into()))?;
    Label::parse(symbol(value)?)
        .map_err(|error| error.to_string())
        .map_err(ProjectError::Invalid)
}

fn parse_style(form: &[lexpr::Value]) -> Result<ObjectStyle, ProjectError> {
    let color = string(&form[2])?.to_owned();
    if !color.starts_with('#')
        || color.len() != 7
        || !color[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(ProjectError::Invalid(
            "style color must be a #RRGGBB value".to_owned(),
        ));
    }
    let mut style = if matches!(form.len(), 6 | 8) {
        let point_diameter = number(form, 3)?;
        let line_width = number(form, 4)?;
        let opacity = number(form, 5)?;
        if !(point_diameter.is_sign_positive()
            && line_width.is_sign_positive()
            && (0.0..=1.0).contains(&opacity))
        {
            return Err(ProjectError::Invalid(
                "style lengths must be positive and opacity must be within 0..=1".to_owned(),
            ));
        }
        ObjectStyle {
            color,
            point_diameter,
            line_width,
            opacity,
            ..ObjectStyle::default()
        }
    } else {
        // Versions 1 and 2 used one size for both the point radius and half
        // the line width in canvas units (`0.03` units per logical pixel).
        let size = number(form, 3)?;
        let opacity = number(form, 4)?;
        if !(size.is_sign_positive() && (0.0..=1.0).contains(&opacity)) {
            return Err(ProjectError::Invalid(
                "style size must be positive and opacity must be within 0..=1".to_owned(),
            ));
        }
        ObjectStyle {
            color,
            point_diameter: size * 50.0,
            line_width: size * 12.5,
            opacity,
            ..ObjectStyle::default()
        }
    };
    if form.len() >= 7 {
        let shape = form.len() - 2;
        let pattern = form.len() - 1;
        style.point_shape = match symbol(&form[shape])? {
            "circle" => PointShape::Circle,
            "square" => PointShape::Square,
            "diamond" => PointShape::Diamond,
            "triangle" => PointShape::Triangle,
            other => {
                return Err(ProjectError::Invalid(format!(
                    "unknown point shape `{other}`",
                )));
            }
        };
        style.line_pattern = match symbol(&form[pattern])? {
            "solid" => LinePattern::Solid,
            "dashed" => LinePattern::Dashed,
            "dotted" => LinePattern::Dotted,
            other => {
                return Err(ProjectError::Invalid(format!(
                    "unknown line pattern `{other}`",
                )));
            }
        };
    }
    Ok(style)
}

fn write_style_binding(output: &mut String, form: &str, label: &Label, binding: &StyleBinding) {
    match binding {
        StyleBinding::Concrete(style) => {
            let point_shape = match style.point_shape {
                PointShape::Circle => "circle",
                PointShape::Square => "square",
                PointShape::Diamond => "diamond",
                PointShape::Triangle => "triangle",
            };
            let line_pattern = match style.line_pattern {
                LinePattern::Solid => "solid",
                LinePattern::Dashed => "dashed",
                LinePattern::Dotted => "dotted",
            };
            let _ = write!(
                output,
                r#" ({form} {label} "{}" {} {} {} {point_shape} {line_pattern})"#,
                style.color, style.point_diameter, style.line_width, style.opacity,
            );
        }
        StyleBinding::Fallback(target) => {
            let form = if form == "style" {
                "style_use"
            } else {
                "style_preset_use"
            };
            let _ = write!(output, " ({form} {label} {target})");
        }
    }
}
