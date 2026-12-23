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

fn write_scripts(output: &mut String, project: &Project) {
    for script in &project.scripts {
        let _ = write!(
            output,
            r#" (script "{}" "{}")"#,
            escape(&script.event),
            escape(&script.source),
        );
    }
}

fn write_styles(output: &mut String, project: &Project) {
    for (label, binding) in &project.object_styles {
        write_style_binding(output, "style", label, binding);
    }
    for (label, binding) in &project.style_presets {
        write_style_binding(output, "style_preset", label, binding);
    }
    for (category, preset) in &project.category_presets {
        let _ = write!(
            output,
            " (style_category {} {preset})",
            style_category_name(*category),
        );
    }
}

/// Writes captions, marks, hidden labels and canvas settings.
fn write_annotations(output: &mut String, project: &Project) {
    for (label, caption) in &project.captions {
        let _ = write!(output, r#" (caption {label} "{}")"#, escape(caption));
    }
    let exists = |label: &Label| project.construction.contains_label(label);
    for (key, kind) in &project.marks {
        if !exists(&key.track) || !exists(&key.point) {
            continue;
        }
        let _ = write!(
            output,
            " (mark {} {}{})",
            key.track,
            key.point,
            mark_kind(*kind),
        );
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
}

fn escape(value: &str) -> String {
    value.replace('\\', r"\\").replace('"', r#"\""#)
}

fn mark_kind(kind: MarkKind) -> &'static str {
    match kind {
        MarkKind::Ordinary => "",
        MarkKind::Trivial => " trivial",
        MarkKind::Ignored => " ignored",
    }
}

fn style_category_name(category: StyleCategory) -> &'static str {
    match category {
        StyleCategory::Point => "point",
        StyleCategory::Line => "line",
        StyleCategory::Conic => "conic",
        StyleCategory::Polygon => "polygon",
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
        "line_through" | "segment" | "ray" | "vector" | "midpoint" | "perpendicular_bisector" => {
            load_relation(project, name, form)
        }
        "parallel_through"
        | "perpendicular_through"
        | "angle_bisector"
        | "line_angle_bisectors" => load_through_or_bisector(project, name, form),
        "intersection" => load_intersection(project, form),
        "intersection_remaining" => load_remaining_intersection(project, form),
        "point_on_locus"
        | "point_on_locus_complex"
        | "circle_center_point"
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

/// Loads the forms that mutate project metadata rather than the construction.
fn load_project_form(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    match name {
        "script" => load_script(project, form),
        "style" | "style_preset" | "style_use" | "style_preset_use" => {
            load_style_binding(project, name, form)
        }
        "style_category" => load_style_category(project, form),
        "caption" => load_caption(project, form),
        "mark" => load_mark(project, form),
        "hide" => load_hidden(project, form),
        "canvas" => load_canvas(project, form),
        other => Err(unknown_form(other)),
    }
}

fn unknown_form(name: &str) -> ProjectError {
    ProjectError::Invalid(format!("unknown or malformed form `{name}`"))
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
        "perpendicular_bisector" => GeoCommand::AddPerpendicularBisector {
            label: parse_label(form, 1)?,
            first: parse_label(form, 2)?,
            second: parse_label(form, 3)?,
        },
        _ => return Err(unknown_form(name)),
    };
    apply(project, command)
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

fn load_script(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if form.len() != 3 {
        return Err(unknown_form("script"));
    }
    project.scripts.push(Script {
        event: string(&form[1])?.to_owned(),
        source: string(&form[2])?.to_owned(),
    });
    Ok(())
}

fn load_style_binding(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    match name {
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
        _ => return Err(unknown_form(name)),
    }
    Ok(())
}

fn load_style_category(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if form.len() != 3 {
        return Err(unknown_form("style_category"));
    }
    let category = parse_style_category(symbol(&form[1])?)?;
    project
        .category_presets
        .insert(category, parse_label(form, 2)?);
    Ok(())
}

fn load_caption(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if form.len() != 3 {
        return Err(unknown_form("caption"));
    }
    project
        .captions
        .insert(parse_label(form, 1)?, string(&form[2])?.to_owned());
    Ok(())
}

fn load_mark(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if !matches!(form.len(), 3..=4) {
        return Err(unknown_form("mark"));
    }
    let kind = if form.len() == 4 {
        parse_mark_kind(symbol(&form[3])?)?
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
    Ok(())
}

fn parse_mark_kind(name: &str) -> Result<MarkKind, ProjectError> {
    match name {
        "trivial" => Ok(MarkKind::Trivial),
        "ignored" => Ok(MarkKind::Ignored),
        other => Err(ProjectError::Invalid(format!(
            "unknown mark kind `{other}`",
        ))),
    }
}

fn load_hidden(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if form.len() != 2 {
        return Err(unknown_form("hide"));
    }
    project.hidden.insert(parse_label(form, 1)?);
    Ok(())
}

fn load_canvas(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if form.len() % 2 != 1 {
        return Err(unknown_form("canvas"));
    }
    for pair in form[1..].chunks(2) {
        let shown = parse_canvas_state(symbol(&pair[1])?)?;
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
    Ok(())
}

fn parse_canvas_state(name: &str) -> Result<bool, ProjectError> {
    match name {
        "on" => Ok(true),
        "off" => Ok(false),
        other => Err(ProjectError::Invalid(format!(
            "unknown canvas setting value `{other}`",
        ))),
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
        | ObjectDefinition::Ray { .. }
        | ObjectDefinition::PointOnLocus { .. } => {
            straight_dependencies_written(definition, written)
        }
        ObjectDefinition::CircleCenterPoint { .. }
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
        | ObjectDefinition::PerpendicularThrough { point, line } => {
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
    let color = parse_style_color(form)?;
    let mut style = parse_style_sizes(form, color)?;
    if form.len() >= 7 {
        let shape = form.len() - 2;
        let pattern = form.len() - 1;
        style.point_shape = parse_point_shape(symbol(&form[shape])?)?;
        style.line_pattern = parse_line_pattern(symbol(&form[pattern])?)?;
    }
    Ok(style)
}

fn parse_style_color(form: &[lexpr::Value]) -> Result<String, ProjectError> {
    let color = string(&form[2])?.to_owned();
    if !color.starts_with('#')
        || color.len() != 7
        || !color[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(ProjectError::Invalid(
            "style color must be a #RRGGBB value".to_owned(),
        ));
    }
    Ok(color)
}

fn parse_style_sizes(form: &[lexpr::Value], color: String) -> Result<ObjectStyle, ProjectError> {
    if matches!(form.len(), 6 | 8) {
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
        return Ok(ObjectStyle {
            color,
            point_diameter,
            line_width,
            opacity,
            ..ObjectStyle::default()
        });
    }
    // Versions 1 and 2 used one size for both the point radius and half
    // the line width in canvas units (`0.03` units per logical pixel).
    let size = number(form, 3)?;
    let opacity = number(form, 4)?;
    if !(size.is_sign_positive() && (0.0..=1.0).contains(&opacity)) {
        return Err(ProjectError::Invalid(
            "style size must be positive and opacity must be within 0..=1".to_owned(),
        ));
    }
    Ok(ObjectStyle {
        color,
        point_diameter: size * 50.0,
        line_width: size * 12.5,
        opacity,
        ..ObjectStyle::default()
    })
}

fn parse_point_shape(name: &str) -> Result<PointShape, ProjectError> {
    match name {
        "circle" => Ok(PointShape::Circle),
        "square" => Ok(PointShape::Square),
        "diamond" => Ok(PointShape::Diamond),
        "triangle" => Ok(PointShape::Triangle),
        other => Err(ProjectError::Invalid(format!(
            "unknown point shape `{other}`",
        ))),
    }
}

fn point_shape_name(shape: PointShape) -> &'static str {
    match shape {
        PointShape::Circle => "circle",
        PointShape::Square => "square",
        PointShape::Diamond => "diamond",
        PointShape::Triangle => "triangle",
    }
}

fn parse_line_pattern(name: &str) -> Result<LinePattern, ProjectError> {
    match name {
        "solid" => Ok(LinePattern::Solid),
        "dashed" => Ok(LinePattern::Dashed),
        "dotted" => Ok(LinePattern::Dotted),
        other => Err(ProjectError::Invalid(format!(
            "unknown line pattern `{other}`",
        ))),
    }
}

fn line_pattern_name(pattern: LinePattern) -> &'static str {
    match pattern {
        LinePattern::Solid => "solid",
        LinePattern::Dashed => "dashed",
        LinePattern::Dotted => "dotted",
    }
}

fn parse_style_category(name: &str) -> Result<StyleCategory, ProjectError> {
    match name {
        "point" => Ok(StyleCategory::Point),
        "line" => Ok(StyleCategory::Line),
        "conic" => Ok(StyleCategory::Conic),
        "polygon" => Ok(StyleCategory::Polygon),
        other => Err(ProjectError::Invalid(format!(
            "unknown style category `{other}`",
        ))),
    }
}

fn write_style_binding(output: &mut String, form: &str, label: &Label, binding: &StyleBinding) {
    match binding {
        StyleBinding::Concrete(style) => {
            let point_shape = point_shape_name(style.point_shape);
            let line_pattern = line_pattern_name(style.line_pattern);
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
