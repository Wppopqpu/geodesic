use geodesic_core::{GeoCommand, Label, LocusParameter, ProjectiveLine, ProjectivePoint};
use geodesic_document::{
    Project, ProjectError, validate_marks, validate_style_references, validate_visibility,
};

use crate::SCHEMA_VERSION;

use super::metadata::load_project_form;
use super::transform::parse_transform;
use super::values::{integer, list, number, parse_label, symbol, unknown_form};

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

fn load_form(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    let head = form
        .first()
        .ok_or_else(|| ProjectError::Invalid("empty project form".into()))?;
    let name = symbol(head)?;
    match name {
        "point" | "point_complex" => load_point(project, name, form),
        "line" | "line_complex" => load_line(project, name, form),
        "line_through"
        | "segment"
        | "ray"
        | "vector"
        | "midpoint"
        | "triangle_center"
        | "perpendicular_bisector" => load_relation(project, name, form),
        "etc_center" => load_etc_center(project, form),
        "etc_center_extraversion" => load_etc_extraversion(project, form),
        "parallel_through"
        | "perpendicular_through"
        | "perpendicular_foot"
        | "angle_bisector"
        | "line_angle_bisectors" => load_through_or_bisector(project, name, form),
        "intersection" => load_intersection(project, form),
        "intersection_remaining" => load_remaining_intersection(project, form),
        "point_on_locus"
        | "point_on_locus_complex"
        | "circle_center_point"
        | "circle_diameter"
        | "circle_center_radius"
        | "circle_three_points" => load_locus_or_circle(project, name, form),
        "conic_five_points" | "ellipse" | "hyperbola" | "parabola" | "center" => {
            load_conic(project, name, form)
        }
        "circular_arc" | "circular_sector" | "semicircle" => load_arc(project, name, form),
        "filled_polygon" | "polygon_area" | "translated_polygon" => {
            load_polygon(project, name, form)
        }
        "regular_polygon" | "regular_polygon_vertex" | "transformed" => {
            load_regular_polygon(project, name, form)
        }
        _ => load_project_form(project, name, form),
    }
}

fn apply(project: &mut Project, command: GeoCommand) -> Result<(), ProjectError> {
    project.construction.apply(command)?;
    Ok(())
}

fn load_point(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    let command = match name {
        "point" => GeoCommand::AddPoint {
            label: parse_label(form, 1)?,
            point: ProjectivePoint::real_affine(number(form, 2)?, number(form, 3)?),
        },
        "point_complex" => GeoCommand::AddPoint {
            label: parse_label(form, 1)?,
            point: ProjectivePoint::new(
                num_complex::Complex64::new(number(form, 2)?, number(form, 3)?),
                num_complex::Complex64::new(number(form, 4)?, number(form, 5)?),
                num_complex::Complex64::new(number(form, 6)?, number(form, 7)?),
            )
            .map_err(|error| error.to_string())
            .map_err(ProjectError::Invalid)?,
        },
        _ => return Err(unknown_form(name)),
    };
    apply(project, command)
}

fn load_line(project: &mut Project, name: &str, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    let command = match name {
        "line" => GeoCommand::AddLine {
            label: parse_label(form, 1)?,
            line: ProjectiveLine::new(
                number(form, 2)?.into(),
                number(form, 3)?.into(),
                number(form, 4)?.into(),
            )
            .map_err(|error| error.to_string())
            .map_err(ProjectError::Invalid)?,
        },
        "line_complex" => GeoCommand::AddLine {
            label: parse_label(form, 1)?,
            line: ProjectiveLine::new(
                num_complex::Complex64::new(number(form, 2)?, number(form, 3)?),
                num_complex::Complex64::new(number(form, 4)?, number(form, 5)?),
                num_complex::Complex64::new(number(form, 6)?, number(form, 7)?),
            )
            .map_err(|error| error.to_string())
            .map_err(ProjectError::Invalid)?,
        },
        _ => return Err(unknown_form(name)),
    };
    apply(project, command)
}

fn load_relation(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    let command = match name {
        "line_through" => GeoCommand::AddLineThrough {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
        },
        "segment" => GeoCommand::AddSegment {
            label: parse_label(form, 1)?,
            start: parse_label(form, 2)?,
            end: parse_label(form, 3)?,
        },
        "ray" => GeoCommand::AddRay {
            label: parse_label(form, 1)?,
            origin: parse_label(form, 2)?,
            through: parse_label(form, 3)?,
        },
        "vector" => GeoCommand::AddVector {
            label: parse_label(form, 1)?,
            start: parse_label(form, 2)?,
            end: parse_label(form, 3)?,
        },
        "midpoint" => GeoCommand::AddMidpoint {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
        },
        "triangle_center" => GeoCommand::AddTriangleCenter {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
            third: parse_label(form, 4)?,
            weights: [number(form, 5)?, number(form, 6)?, number(form, 7)?],
        },
        "perpendicular_bisector" => GeoCommand::AddPerpendicularBisector {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
        },
        _ => return Err(unknown_form(name)),
    };
    apply(project, command)
}

fn load_etc_center(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if form.len() != 6 {
        return Err(ProjectError::Invalid(
            "expected exactly five ETC center arguments".into(),
        ));
    }
    let id = form
        .get(2)
        .and_then(lexpr::Value::as_u64)
        .map(u32::try_from)
        .and_then(Result::ok)
        .ok_or_else(|| ProjectError::Invalid("expected ETC id as unsigned integer".into()))?;
    apply(
        project,
        GeoCommand::AddEtcCenter {
            label: parse_label(form, 1)?,
            id,
            first: parse_label(form, 3)?,
            second: parse_label(form, 4)?,
            third: parse_label(form, 5)?,
        },
    )
}

fn load_etc_extraversion(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if form.len() != 7 {
        return Err(ProjectError::Invalid(
            "expected six ETC extraversion arguments".into(),
        ));
    }
    let mode = symbol(&form[6])?
        .parse()
        .map_err(str::to_owned)
        .map_err(ProjectError::Invalid)?;
    let id = form[2]
        .as_u64()
        .map(u32::try_from)
        .and_then(Result::ok)
        .ok_or_else(|| ProjectError::Invalid("expected ETC id as unsigned integer".into()))?;
    apply(
        project,
        GeoCommand::AddEtcCenterExtraversion {
            label: parse_label(form, 1)?,
            id,
            first: parse_label(form, 3)?,
            second: parse_label(form, 4)?,
            third: parse_label(form, 5)?,
            mode,
        },
    )
}

fn load_through_or_bisector(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    let command = match name {
        "parallel_through" => GeoCommand::AddParallelThrough {
            label: parse_label(form, 1)?,
            point: parse_label(form, 2)?,
            line: parse_label(form, 3)?,
        },
        "perpendicular_through" => GeoCommand::AddPerpendicularThrough {
            label: parse_label(form, 1)?,
            point: parse_label(form, 2)?,
            line: parse_label(form, 3)?,
        },
        "perpendicular_foot" => GeoCommand::AddPerpendicularFoot {
            label: parse_label(form, 1)?,
            point: parse_label(form, 2)?,
            line: parse_label(form, 3)?,
        },
        "angle_bisector" => GeoCommand::AddAngleBisector {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            vertex: parse_label(form, 3)?,
            second: parse_label(form, 4)?,
        },
        "line_angle_bisectors" => GeoCommand::AddLineAngleBisectors {
            first_label: parse_label(form, 1)?,
            second_label: parse_label(form, 2)?,
            first: parse_label(form, 3)?,
            second: parse_label(form, 4)?,
        },
        _ => return Err(unknown_form(name)),
    };
    apply(project, command)
}

fn load_intersection(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    let branch = match form.get(4) {
        Some(value) => u32::try_from(integer(value)?).map_err(|_| {
            ProjectError::Invalid("intersection branch must be a positive integer".into())
        })?,
        None => 1,
    };
    apply(
        project,
        GeoCommand::AddIntersection {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
            branch,
        },
    )
}

fn load_remaining_intersection(
    project: &mut Project,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    let index = u32::try_from(integer(form.get(4).ok_or_else(|| {
        ProjectError::Invalid("intersection_remaining requires an index".into())
    })?)?)
    .map_err(|_| {
        ProjectError::Invalid("intersection_remaining index must be a positive integer".into())
    })?;
    let excluded = form[5..]
        .iter()
        .map(|value| {
            Label::parse(symbol(value)?)
                .map_err(|error| error.to_string())
                .map_err(ProjectError::Invalid)
        })
        .collect::<Result<Vec<_>, _>>()?;
    apply(
        project,
        GeoCommand::AddRemainingIntersection {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
            excluded,
            index,
        },
    )
}

fn load_locus_or_circle(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    let command = match name {
        "point_on_locus" => GeoCommand::AddPointOnLocus {
            label: parse_label(form, 1)?,
            locus: parse_label(form, 2)?,
            parameter: LocusParameter::real(number(form, 3)?),
        },
        "point_on_locus_complex" => GeoCommand::AddPointOnLocus {
            label: parse_label(form, 1)?,
            locus: parse_label(form, 2)?,
            parameter: LocusParameter::complex(number(form, 3)?, number(form, 4)?),
        },
        "circle_center_point" => GeoCommand::AddCircleCenterPoint {
            label: parse_label(form, 1)?,
            center: parse_label(form, 2)?,
            point: parse_label(form, 3)?,
        },
        "circle_diameter" => GeoCommand::AddCircleDiameter {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
        },
        "circle_center_radius" => GeoCommand::AddCircleCenterRadius {
            label: parse_label(form, 1)?,
            center: parse_label(form, 2)?,
            radius: number(form, 3)?,
        },
        "circle_three_points" => GeoCommand::AddCircleThreePoints {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
            third: parse_label(form, 4)?,
        },
        _ => return Err(unknown_form(name)),
    };
    apply(project, command)
}

fn load_conic(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    let command = match name {
        "conic_five_points" => GeoCommand::AddConicFivePoints {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
            third: parse_label(form, 4)?,
            fourth: parse_label(form, 5)?,
            fifth: parse_label(form, 6)?,
        },
        "ellipse" => GeoCommand::AddEllipseFociPoint {
            label: parse_label(form, 1)?,
            first_focus: parse_label(form, 2)?,
            second_focus: parse_label(form, 3)?,
            point: parse_label(form, 4)?,
        },
        "hyperbola" => GeoCommand::AddHyperbolaFociPoint {
            label: parse_label(form, 1)?,
            first_focus: parse_label(form, 2)?,
            second_focus: parse_label(form, 3)?,
            point: parse_label(form, 4)?,
        },
        "parabola" => GeoCommand::AddParabolaFocusDirectrix {
            label: parse_label(form, 1)?,
            focus: parse_label(form, 2)?,
            directrix: parse_label(form, 3)?,
        },
        "center" => GeoCommand::AddConicCenter {
            label: parse_label(form, 1)?,
            conic: parse_label(form, 2)?,
        },
        _ => return Err(unknown_form(name)),
    };
    apply(project, command)
}

fn load_arc(project: &mut Project, name: &str, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    let command = match name {
        "circular_arc" => GeoCommand::AddCircularArc {
            label: parse_label(form, 1)?,
            center: parse_label(form, 2)?,
            start: parse_label(form, 3)?,
            end: parse_label(form, 4)?,
        },
        "circular_sector" => GeoCommand::AddCircularSector {
            label: parse_label(form, 1)?,
            center: parse_label(form, 2)?,
            start: parse_label(form, 3)?,
            end: parse_label(form, 4)?,
        },
        "semicircle" => GeoCommand::AddSemicircle {
            label: parse_label(form, 1)?,
            start: parse_label(form, 2)?,
            end: parse_label(form, 3)?,
        },
        _ => return Err(unknown_form(name)),
    };
    apply(project, command)
}

fn load_polygon(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    let command = match name {
        "filled_polygon" => GeoCommand::RestoreFilledPolygon {
            label: parse_label(form, 1)?,
            vertices: (2..form.len())
                .map(|index| parse_label(form, index))
                .collect::<Result<_, _>>()?,
        },
        "polygon_area" if form.len() == 3 => GeoCommand::AddPolygonArea {
            label: parse_label(form, 1)?,
            polygon: parse_label(form, 2)?,
        },
        "translated_polygon" if form.len() == 5 => GeoCommand::AddTranslatedPolygon {
            label: parse_label(form, 1)?,
            polygon: parse_label(form, 2)?,
            dx: number(form, 3)?,
            dy: number(form, 4)?,
        },
        _ => return Err(unknown_form(name)),
    };
    apply(project, command)
}

fn load_regular_polygon(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    let command = match name {
        "regular_polygon" if form.len() == 5 => GeoCommand::RestoreRegularPolygon {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
            sides: u32::try_from(integer(&form[4])?)
                .map_err(|_| ProjectError::Invalid("invalid polygon side count".into()))?,
        },
        "regular_polygon_vertex" if form.len() == 4 => GeoCommand::AddRegularPolygonVertex {
            label: parse_label(form, 1)?,
            polygon: parse_label(form, 2)?,
            index: u32::try_from(integer(&form[3])?)
                .map_err(|_| ProjectError::Invalid("invalid polygon vertex index".into()))?,
        },
        "transformed" if form.len() == 4 => GeoCommand::AddTransformed {
            label: parse_label(form, 1)?,
            object: parse_label(form, 2)?,
            transform: parse_transform(&form[3])?,
        },
        _ => return Err(unknown_form(name)),
    };
    apply(project, command)
}
