use geodesic_core::{
    GeoCommand, Label, LocusParameter, PolarConicMode, ProjectiveLine, ProjectivePoint,
    TangentGroup, TangentRenderability, TangentSide,
};
use geodesic_document::{
    Project, ProjectError, validate_marks, validate_style_references, validate_visibility,
};

use crate::SCHEMA_VERSION;

use super::metadata::load_project_form;
use super::transform::parse_transform;
use super::values::{integer, list, number, parse_label, symbol, unknown_form};

type SavedStateForms = (
    Vec<Vec<lexpr::Value>>,
    Vec<Vec<lexpr::Value>>,
    Vec<Vec<lexpr::Value>>,
    Vec<Vec<lexpr::Value>>,
);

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
    project
        .construction
        .set_legacy_intersection_order(version <= 13);
    let (intersection_states, intersection_views, point_tangent_states, common_tangent_states) =
        load_construction_forms(&mut project, &root[2..], version)?;
    let has_saved_intersection_views = !intersection_views.is_empty();
    project.construction.set_legacy_intersection_order(false);
    let restored = restore_intersection_states(&mut project, intersection_states, version)?;
    restore_intersection_views(&mut project, intersection_views, &restored, version)?;
    if !restored.is_empty() && has_saved_intersection_views {
        project
            .construction
            .migrate_intersection_views()
            .map_err(|error| error.to_string())
            .map_err(ProjectError::Invalid)?;
    }
    restore_common_tangent_states(&mut project, common_tangent_states, version)?;
    restore_point_tangent_states(&mut project, point_tangent_states, version)?;
    if version < i64::from(SCHEMA_VERSION) {
        project.construction.initialize_intersection_branches();
        if version <= 14 {
            project.construction.initialize_legacy_remaining_views();
        }
    }
    validate_style_references(&project)?;
    validate_marks(&project)?;
    validate_visibility(&project)?;
    Ok(project)
}

fn load_construction_forms(
    project: &mut Project,
    forms: &[lexpr::Value],
    version: i64,
) -> Result<SavedStateForms, ProjectError> {
    let mut intersection_states = Vec::new();
    let mut intersection_views = Vec::new();
    let mut common_tangent_states = Vec::new();
    let mut point_tangent_states = Vec::new();
    for form in forms {
        let form = list(form, "project form")?;
        let head = form.first().and_then(lexpr::Value::as_symbol);
        if let Some((minimum, message)) = state_form_version(head) {
            if version < minimum {
                return Err(ProjectError::Invalid(message.into()));
            }
            match state_form_kind(head) {
                Some(StateFormKind::IntersectionState) => intersection_states.push(form),
                Some(StateFormKind::IntersectionViews) => intersection_views.push(form),
                Some(StateFormKind::CommonTangentState) => common_tangent_states.push(form),
                Some(StateFormKind::PointTangentState) => point_tangent_states.push(form),
                None => {}
            }
            continue;
        }
        check_form_version(head, version)?;
        load_form(project, &form)?;
    }
    Ok((
        intersection_states,
        intersection_views,
        point_tangent_states,
        common_tangent_states,
    ))
}

#[derive(Clone, Copy)]
enum StateFormKind {
    IntersectionState,
    IntersectionViews,
    CommonTangentState,
    PointTangentState,
}

fn state_form_kind(head: Option<&str>) -> Option<StateFormKind> {
    match head {
        Some("intersection_state") => Some(StateFormKind::IntersectionState),
        Some("intersection_views") => Some(StateFormKind::IntersectionViews),
        Some("common_tangent_state") => Some(StateFormKind::CommonTangentState),
        Some("point_tangent_state") => Some(StateFormKind::PointTangentState),
        _ => None,
    }
}

fn state_form_version(head: Option<&str>) -> Option<(i64, &'static str)> {
    match state_form_kind(head) {
        Some(StateFormKind::IntersectionState) => {
            Some((14, "intersection state requires version 14"))
        }
        Some(StateFormKind::IntersectionViews) => {
            Some((15, "intersection views require version 15"))
        }
        Some(StateFormKind::CommonTangentState) => {
            Some((17, "common tangent state requires version 17"))
        }
        Some(StateFormKind::PointTangentState) => {
            Some((19, "point tangent state requires version 19"))
        }
        None => None,
    }
}

fn restore_point_tangent_states(
    project: &mut Project,
    forms: Vec<Vec<lexpr::Value>>,
    version: i64,
) -> Result<std::collections::BTreeSet<(Label, Label)>, ProjectError> {
    let mut seen = std::collections::BTreeSet::new();
    for form in forms {
        if form.len() != 5 {
            return Err(ProjectError::Invalid(
                "point tangent state requires exactly two slots".into(),
            ));
        }
        let point = parse_label(&form, 1)?;
        let conic = parse_label(&form, 2)?;
        let pair = (point.clone(), conic.clone());
        if version < 19 || !seen.insert(pair) {
            return Err(ProjectError::Invalid(
                "invalid point tangent state pair".into(),
            ));
        }
        let anchors = form[3..]
            .iter()
            .map(parse_intersection_anchor)
            .collect::<Result<Vec<_>, _>>()?;
        project
            .construction
            .restore_point_tangent_branches(&point, &conic, anchors)?;
    }
    Ok(seen)
}

fn check_form_version(head: Option<&str>, version: i64) -> Result<(), ProjectError> {
    let (minimum, message) = match head {
        Some("tangent" | "tangent_from_point" | "common_tangent" | "mark_tangency") => {
            (16, "tangent forms require schema version 16")
        }
        Some("tangent_remaining" | "common_tangent_remaining") => {
            (22, "remaining tangent forms require schema version 22")
        }
        Some("pole" | "polar" | "tangent_point") => (
            18,
            "pole, polar, and tangent point forms require schema version 18",
        ),
        Some("tangent_at_point") => (20, "tangent-at-point forms require schema version 20"),
        Some("polar_conic") => (21, "polar conic forms require schema version 21"),
        _ => return Ok(()),
    };
    if version < minimum {
        return Err(ProjectError::Invalid(message.into()));
    }
    Ok(())
}

fn restore_common_tangent_states(
    project: &mut Project,
    forms: Vec<Vec<lexpr::Value>>,
    version: i64,
) -> Result<std::collections::BTreeSet<(Label, Label)>, ProjectError> {
    let mut seen = std::collections::BTreeSet::new();
    for form in forms {
        if form.len() != 7 {
            return Err(ProjectError::Invalid(
                "common tangent state requires exactly four slots".into(),
            ));
        }
        let first = parse_label(&form, 1)?;
        let second = parse_label(&form, 2)?;
        let pair = (first.clone(), second.clone());
        if version < 17 || first > second || !seen.insert(pair) {
            return Err(ProjectError::Invalid(
                "invalid common tangent state pair".into(),
            ));
        }
        let mut anchors = Vec::with_capacity(4);
        for value in &form[3..] {
            let slot = list(value, "common tangent slot")?;
            if slot.first().and_then(lexpr::Value::as_symbol) != Some("slot")
                || !matches!(slot.len(), 2 | 4)
            {
                return Err(ProjectError::Invalid("invalid common tangent slot".into()));
            }
            anchors.push(parse_intersection_anchor(&slot[1])?);
            if slot.len() == 4 {
                // Schema 17 persisted classification metadata. It remains
                // accepted for migration, but runtime state now stores only
                // the dual-line anchors.
                let _ = parse_tangent_group(&slot[2], &slot[3])?;
            }
        }
        project
            .construction
            .restore_common_tangent_branches(&first, &second, anchors)?;
    }
    Ok(seen)
}

fn parse_tangent_group(
    renderability: &lexpr::Value,
    side: &lexpr::Value,
) -> Result<Option<TangentGroup>, ProjectError> {
    let renderability = symbol(renderability)?;
    let side = symbol(side)?;
    if renderability == "none" || side == "none" {
        if renderability == "none" && side == "none" {
            return Ok(None);
        }
        return Err(ProjectError::Invalid(
            "common tangent slot group is incomplete".into(),
        ));
    }
    let renderability = match renderability {
        "renderable" => TangentRenderability::Renderable,
        "not_renderable" => TangentRenderability::NotRenderable,
        _ => {
            return Err(ProjectError::Invalid(
                "invalid common tangent renderability".into(),
            ));
        }
    };
    let side = match side {
        "outer" => TangentSide::Outer,
        "inner" => TangentSide::Inner,
        "unclassified" => TangentSide::Unclassified,
        _ => {
            return Err(ProjectError::Invalid("invalid common tangent side".into()));
        }
    };
    Ok(Some(TangentGroup {
        renderability,
        side,
    }))
}

fn restore_intersection_states(
    project: &mut Project,
    intersection_states: Vec<Vec<lexpr::Value>>,
    version: i64,
) -> Result<std::collections::BTreeSet<(Label, Label)>, ProjectError> {
    let mut seen = std::collections::BTreeSet::new();
    let mut restored = std::collections::BTreeSet::new();
    for form in intersection_states {
        let first = parse_label(&form, 1)?;
        let second = parse_label(&form, 2)?;
        if !seen.insert((first.clone(), second.clone())) {
            return Err(ProjectError::Invalid("duplicate intersection state".into()));
        }
        if version == 14
            && !project.construction.definitions().any(|(_, definition)| {
                matches!(
                    definition,
                    geodesic_core::ObjectDefinition::Intersection {
                        first: a, second: b, ..
                    } | geodesic_core::ObjectDefinition::RemainingIntersection {
                        first: a, second: b, ..
                    } if a == &first && b == &second,
                )
            })
        {
            return Err(ProjectError::Invalid(
                "unreferenced intersection state".into(),
            ));
        }
        if version >= 15 && first > second {
            return Err(ProjectError::Invalid(
                "noncanonical intersection state".into(),
            ));
        }
        let anchors = form[3..]
            .iter()
            .map(parse_intersection_anchor)
            .collect::<Result<Vec<_>, _>>()?;
        let pair = canonical_pair(&first, &second);
        if restored.insert(pair) {
            project
                .construction
                .restore_intersection_branches(&first, &second, anchors)?;
        } else {
            project
                .construction
                .merge_legacy_intersection_branches(&first, &second, &anchors)?;
        }
    }
    Ok(restored)
}

fn canonical_pair(first: &Label, second: &Label) -> (Label, Label) {
    if first <= second {
        (first.clone(), second.clone())
    } else {
        (second.clone(), first.clone())
    }
}

fn restore_intersection_views(
    project: &mut Project,
    forms: Vec<Vec<lexpr::Value>>,
    restored: &std::collections::BTreeSet<(Label, Label)>,
    version: i64,
) -> Result<(), ProjectError> {
    if forms.is_empty() {
        if !restored.is_empty() && (15..i64::from(SCHEMA_VERSION)).contains(&version) {
            return Err(ProjectError::Invalid("missing intersection views".into()));
        }
        return Ok(());
    }
    let mut seen = std::collections::BTreeSet::new();
    for form in forms {
        if form.len() != 6 {
            return Err(ProjectError::Invalid("invalid intersection views".into()));
        }
        let first = parse_label(&form, 1)?;
        let second = parse_label(&form, 2)?;
        let pair = (first.clone(), second.clone());
        if first > second || !restored.contains(&pair) || !seen.insert(pair) {
            return Err(ProjectError::Invalid(
                "invalid intersection view pair".into(),
            ));
        }
        let views = [
            parse_intersection_view(&form[3], "forward")?,
            parse_intersection_view(&form[4], "reverse")?,
            parse_intersection_view(&form[5], "remaining")?,
        ];
        project
            .construction
            .restore_intersection_views(&first, &second, views)?;
    }
    if version >= 15 && &seen != restored {
        return Err(ProjectError::Invalid("missing intersection views".into()));
    }
    Ok(())
}

fn parse_intersection_view(
    value: &lexpr::Value,
    name: &str,
) -> Result<Option<Vec<usize>>, ProjectError> {
    let form = list(value, "intersection view")?;
    if form.first().and_then(lexpr::Value::as_symbol) != Some(name) {
        return Err(ProjectError::Invalid("invalid intersection view".into()));
    }
    if form.len() == 2 && form[1].as_symbol() == Some("none") {
        return Ok(None);
    }
    form[1..]
        .iter()
        .map(|value| {
            usize::try_from(integer(value)?)
                .ok()
                .and_then(|slot| slot.checked_sub(1))
                .ok_or_else(|| ProjectError::Invalid("invalid intersection view slot".into()))
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

fn parse_intersection_anchor(
    value: &lexpr::Value,
) -> Result<Option<ProjectivePoint>, ProjectError> {
    if value.as_symbol() == Some("none") {
        return Ok(None);
    }
    let form = list(value, "intersection anchor")?;
    if form.len() != 7 || form.first().and_then(lexpr::Value::as_symbol) != Some("point") {
        return Err(ProjectError::Invalid("invalid intersection anchor".into()));
    }
    ProjectivePoint::new(
        num_complex::Complex64::new(number(&form, 1)?, number(&form, 2)?),
        num_complex::Complex64::new(number(&form, 3)?, number(&form, 4)?),
        num_complex::Complex64::new(number(&form, 5)?, number(&form, 6)?),
    )
    .map(Some)
    .map_err(|error| error.to_string())
    .map_err(ProjectError::Invalid)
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
        "tangent_remaining" | "common_tangent_remaining" => {
            load_remaining_tangent(project, name, form)
        }
        "point_on_locus"
        | "point_on_locus_complex"
        | "circle_center_point"
        | "circle_diameter"
        | "circle_center_radius"
        | "circle_three_points" => load_locus_or_circle(project, name, form),
        "conic_five_points" | "ellipse" | "hyperbola" | "parabola" | "center" | "polar_conic" => {
            load_conic(project, name, form)
        }
        "tangent" | "tangent_from_point" | "common_tangent" => load_tangent(project, name, form),
        "pole" | "polar" | "tangent_point" | "tangent_at_point" => {
            load_duality(project, name, form)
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

fn load_remaining_tangent(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    if form.len() < 5 {
        return Err(ProjectError::Invalid(format!(
            "{name} requires at least four arguments",
        )));
    }
    let index = u32::try_from(integer(&form[4])?)
        .map_err(|_| ProjectError::Invalid(format!("{name} index must be a positive integer")))?;
    let excluded = form[5..]
        .iter()
        .map(|value| {
            Label::parse(symbol(value)?)
                .map_err(|error| error.to_string())
                .map_err(ProjectError::Invalid)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let command = match name {
        "tangent_remaining" => GeoCommand::AddRemainingTangentFromPoint {
            label: parse_label(form, 1)?,
            point: parse_label(form, 2)?,
            conic: parse_label(form, 3)?,
            excluded,
            index,
        },
        "common_tangent_remaining" => GeoCommand::AddRemainingCommonTangent {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
            excluded,
            index,
        },
        _ => return Err(unknown_form(name)),
    };
    apply(project, command)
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
        "polar_conic" => {
            if form.len() != 5 {
                return Err(ProjectError::Invalid(
                    "polar_conic requires exactly four arguments".into(),
                ));
            }
            let mode = PolarConicMode::parse(symbol(&form[4])?).ok_or_else(|| {
                ProjectError::Invalid("polar_conic mode must be polar_lines or pole_locus".into())
            })?;
            GeoCommand::AddPolarConic {
                label: parse_label(form, 1)?,
                reference: parse_label(form, 2)?,
                target: parse_label(form, 3)?,
                mode,
            }
        }
        _ => return Err(unknown_form(name)),
    };
    apply(project, command)
}

fn load_tangent(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    if form.len() != 5 {
        return Err(ProjectError::Invalid(format!(
            "{name} requires exactly four arguments",
        )));
    }
    let index = u32::try_from(integer(&form[4])?)
        .map_err(|_| ProjectError::Invalid(format!("{name} index must be a positive integer")))?;
    let command = match name {
        "tangent" | "tangent_from_point" => GeoCommand::AddTangentFromPoint {
            label: parse_label(form, 1)?,
            point: parse_label(form, 2)?,
            conic: parse_label(form, 3)?,
            index,
        },
        "common_tangent" => GeoCommand::AddCommonTangent {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
            index,
        },
        _ => return Err(unknown_form(name)),
    };
    apply(project, command)
}

fn load_duality(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    if form.len() != 4 {
        return Err(ProjectError::Invalid(format!(
            "{name} requires exactly three arguments",
        )));
    }
    let command = match name {
        "pole" => GeoCommand::AddPoleFromLine {
            label: parse_label(form, 1)?,
            line: parse_label(form, 2)?,
            conic: parse_label(form, 3)?,
        },
        "polar" => GeoCommand::AddPolarFromPoint {
            label: parse_label(form, 1)?,
            point: parse_label(form, 2)?,
            conic: parse_label(form, 3)?,
        },
        "tangent_point" => GeoCommand::AddTangentPoint {
            label: parse_label(form, 1)?,
            tangent: parse_label(form, 2)?,
            conic: parse_label(form, 3)?,
        },
        "tangent_at_point" => GeoCommand::AddTangentAtPoint {
            label: parse_label(form, 1)?,
            point: parse_label(form, 2)?,
            conic: parse_label(form, 3)?,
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
