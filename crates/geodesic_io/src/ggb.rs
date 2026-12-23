use std::io::{Cursor, Read};

use geodesic_core::{GeoCommand, Label, ProjectiveLine, ProjectivePoint};
use geodesic_document::{CompatibilityPlaceholder, CompatibilityReport, Project, ProjectError};

/// Failure while importing a `.ggb` archive.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    /// The archive or its construction XML is malformed.
    #[error("invalid .ggb archive: {0}")]
    Archive(String),
    /// A supported object could not be represented as a document command.
    #[error(transparent)]
    Project(#[from] ProjectError),
}

impl From<geodesic_core::CommandError> for ImportError {
    fn from(error: geodesic_core::CommandError) -> Self {
        Self::Project(ProjectError::from(error))
    }
}

/// Imports supported geometric constructions from a read-only `.ggb` archive.
///
/// Unsupported objects become [`CompatibilityPlaceholder`] values. Legacy
/// `GGBScript` is detected but never executed or retained.
///
/// # Errors
/// Returns an error for malformed ZIP/XML input or invalid supported objects.
pub fn import_ggb(bytes: &[u8]) -> Result<(Project, CompatibilityReport), ImportError> {
    let xml = read_archive_xml(bytes)?;
    let document = parse_document(&xml)?;
    let mut project = Project::default();
    let mut report = CompatibilityReport {
        ignored_ggb_script: document
            .descendants()
            .any(|node| node.tag_name().name().eq_ignore_ascii_case("script")),
        ..CompatibilityReport::default()
    };
    import_elements(&document, &mut project, &mut report)?;
    import_commands(&document, &mut project, &mut report);
    Ok((project, report))
}

fn read_archive_xml(bytes: &[u8]) -> Result<String, ImportError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| error.to_string())
        .map_err(ImportError::Archive)?;
    let mut xml = String::new();
    archive
        .by_name("geogebra.xml")
        .map_err(|error| error.to_string())
        .map_err(ImportError::Archive)?
        .read_to_string(&mut xml)
        .map_err(|error| error.to_string())
        .map_err(ImportError::Archive)?;
    Ok(xml)
}

fn parse_document(xml: &str) -> Result<roxmltree::Document<'_>, ImportError> {
    roxmltree::Document::parse(xml)
        .map_err(|error| error.to_string())
        .map_err(ImportError::Archive)
}

fn import_elements(
    document: &roxmltree::Document<'_>,
    project: &mut Project,
    report: &mut CompatibilityReport,
) -> Result<(), ImportError> {
    for element in document
        .descendants()
        .filter(|node| node.has_tag_name("element"))
    {
        import_element(&element, project, report)?;
    }
    Ok(())
}

fn import_element(
    element: &roxmltree::Node<'_, '_>,
    project: &mut Project,
    report: &mut CompatibilityReport,
) -> Result<(), ImportError> {
    let source_type = element.attribute("type").unwrap_or("unknown");
    let source_label = element.attribute("label").unwrap_or("unnamed");
    let converted = match source_type {
        "point" => import_point(element, project)?,
        "line" => import_line(element, project)?,
        _ => false,
    };
    if converted {
        report.converted += 1;
        if element.attribute("visible") == Some("false")
            && let Ok(label) = Label::parse(source_label)
        {
            project.hidden.insert(label);
        }
    } else {
        report.placeholders.push(CompatibilityPlaceholder {
            label: source_label.to_owned(),
            source_type: source_type.to_owned(),
            definition_summary: element
                .attribute("definition")
                .unwrap_or("unsupported object")
                .to_owned(),
            dependencies: Vec::new(),
        });
    }
    Ok(())
}

fn import_point(
    element: &roxmltree::Node<'_, '_>,
    project: &mut Project,
) -> Result<bool, ImportError> {
    let Some(coords) = element
        .descendants()
        .find(|node| node.has_tag_name("coords"))
    else {
        return Ok(false);
    };
    let Ok(label) = Label::parse(element.attribute("label").unwrap_or("unnamed")) else {
        return Ok(false);
    };
    let x = xml_number(&coords, "x")?;
    let y = xml_number(&coords, "y")?;
    let z = xml_number(&coords, "z")?;
    project.construction.apply(GeoCommand::AddPoint {
        label,
        point: ProjectivePoint::new(x.into(), y.into(), z.into())
            .map_err(|error| error.to_string())
            .map_err(ProjectError::Invalid)?,
    })?;
    Ok(true)
}

fn import_line(
    element: &roxmltree::Node<'_, '_>,
    project: &mut Project,
) -> Result<bool, ImportError> {
    let Some(coords) = element
        .descendants()
        .find(|node| node.has_tag_name("coords"))
    else {
        return Ok(false);
    };
    let Ok(label) = Label::parse(element.attribute("label").unwrap_or("unnamed")) else {
        return Ok(false);
    };
    let x = xml_number(&coords, "x")?;
    let y = xml_number(&coords, "y")?;
    let z = xml_number(&coords, "z")?;
    project.construction.apply(GeoCommand::AddLine {
        label,
        line: ProjectiveLine::new(x.into(), y.into(), z.into())
            .map_err(|error| error.to_string())
            .map_err(ProjectError::Invalid)?,
    })?;
    Ok(true)
}

fn import_commands(
    document: &roxmltree::Document<'_>,
    project: &mut Project,
    report: &mut CompatibilityReport,
) {
    for command in document
        .descendants()
        .filter(|node| node.has_tag_name("command"))
    {
        let applied_label = import_command(&command)
            .and_then(|(label, command)| project.construction.apply(command).ok().map(|()| label));
        match applied_label {
            Some(label) => {
                report.converted += 1;
                report
                    .placeholders
                    .retain(|placeholder| placeholder.label != label.to_string());
            }
            None => mark_unsupported_command(report, command),
        }
    }
}

fn import_command(node: &roxmltree::Node<'_, '_>) -> Option<(Label, GeoCommand)> {
    let input = node.children().find(|child| child.has_tag_name("input"))?;
    let output = node.children().find(|child| child.has_tag_name("output"))?;
    let label = xml_label(output.attribute("a0")?)?;
    match node.attribute("name")? {
        "Polygon" => import_polygon(&input, output.attributes().count(), label),
        "Semicircle" => import_semicircle(&input, label),
        "CircleArc" | "CircularArc" => import_circular_arc(&input, label),
        "CircleSector" | "CircularSector" => import_circular_sector(&input, label),
        "Circle" => import_circle(&input, label),
        name => import_simple_command(&input, name, label),
    }
}

fn import_polygon(
    input: &roxmltree::Node<'_, '_>,
    output_attributes: usize,
    label: Label,
) -> Option<(Label, GeoCommand)> {
    let first = xml_label(input.attribute("a0")?)?;
    let second = input.attribute("a1")?;
    // GeoGebra commonly emits additional edge outputs; importing those as
    // independent objects would violate the native filled-only model.
    if output_attributes != 1 {
        return None;
    }
    if input.attributes().count() == 3
        && let Ok(sides) = input.attribute("a2")?.parse::<u32>()
    {
        return Some((
            label.clone(),
            GeoCommand::AddRegularPolygon {
                label,
                first,
                second: xml_label(second)?,
                sides,
            },
        ));
    }
    let mut vertices = Vec::new();
    for index in 0..input.attributes().count() {
        vertices.push(xml_label(input.attribute(format!("a{index}").as_str())?)?);
    }
    Some((
        label.clone(),
        GeoCommand::AddFilledPolygon { label, vertices },
    ))
}

fn import_semicircle(input: &roxmltree::Node<'_, '_>, label: Label) -> Option<(Label, GeoCommand)> {
    let first = xml_label(input.attribute("a0")?)?;
    let second = input.attribute("a1")?;
    if input.attribute("a2").is_some() {
        return None;
    }
    Some((
        label.clone(),
        GeoCommand::AddSemicircle {
            label,
            start: first,
            end: xml_label(second)?,
        },
    ))
}

fn import_circular_arc(
    input: &roxmltree::Node<'_, '_>,
    label: Label,
) -> Option<(Label, GeoCommand)> {
    let first = xml_label(input.attribute("a0")?)?;
    let second = input.attribute("a1")?;
    let third = input.attribute("a2")?;
    if input.attribute("a3").is_some() {
        return None;
    }
    Some((
        label.clone(),
        GeoCommand::AddCircularArc {
            label,
            center: first,
            start: xml_label(second)?,
            end: xml_label(third)?,
        },
    ))
}

fn import_circular_sector(
    input: &roxmltree::Node<'_, '_>,
    label: Label,
) -> Option<(Label, GeoCommand)> {
    let first = xml_label(input.attribute("a0")?)?;
    let second = input.attribute("a1")?;
    let third = input.attribute("a2")?;
    if input.attribute("a3").is_some() {
        return None;
    }
    Some((
        label.clone(),
        GeoCommand::AddCircularSector {
            label,
            center: first,
            start: xml_label(second)?,
            end: xml_label(third)?,
        },
    ))
}

fn import_circle(input: &roxmltree::Node<'_, '_>, label: Label) -> Option<(Label, GeoCommand)> {
    let first = xml_label(input.attribute("a0")?)?;
    let second = input.attribute("a1")?;
    if input.attribute("a3").is_some() {
        return None;
    }
    let command = if let Some(third) = input.attribute("a2") {
        GeoCommand::AddCircleThreePoints {
            label: label.clone(),
            first,
            second: xml_label(second)?,
            third: xml_label(third)?,
        }
    } else if let Ok(radius) = second.parse::<f64>() {
        GeoCommand::AddCircleCenterRadius {
            label: label.clone(),
            center: first,
            radius,
        }
    } else {
        GeoCommand::AddCircleCenterPoint {
            label: label.clone(),
            center: first,
            point: xml_label(second)?,
        }
    };
    Some((label, command))
}

fn import_simple_command(
    input: &roxmltree::Node<'_, '_>,
    command_name: &str,
    label: Label,
) -> Option<(Label, GeoCommand)> {
    let first = xml_label(input.attribute("a0")?)?;
    let second = xml_label(input.attribute("a1")?)?;
    let command = match command_name {
        "Segment" => GeoCommand::AddSegment {
            label: label.clone(),
            start: first,
            end: second,
        },
        "Ray" => GeoCommand::AddRay {
            label: label.clone(),
            origin: first,
            through: second,
        },
        "Vector" => GeoCommand::AddVector {
            label: label.clone(),
            start: first,
            end: second,
        },
        "Midpoint" => GeoCommand::AddMidpoint {
            label: label.clone(),
            first,
            second,
        },
        "LineBisector" => GeoCommand::AddPerpendicularBisector {
            label: label.clone(),
            first,
            second,
        },
        _ => return None,
    };
    Some((label, command))
}

fn mark_unsupported_command(report: &mut CompatibilityReport, node: roxmltree::Node<'_, '_>) {
    let Some(output) = node.children().find(|child| child.has_tag_name("output")) else {
        return;
    };
    let definition_summary = node.attribute("name").unwrap_or("unsupported command");
    let dependencies = node
        .children()
        .find(|child| child.has_tag_name("input"))
        .map(command_dependencies)
        .unwrap_or_default();
    for attribute in output.attributes().filter(|attribute| {
        attribute
            .name()
            .strip_prefix('a')
            .map(str::parse::<usize>)
            .is_some_and(|index| index.is_ok())
    }) {
        let label = attribute.value();
        if let Some(existing) = report
            .placeholders
            .iter_mut()
            .find(|placeholder| placeholder.label == label)
        {
            definition_summary.clone_into(&mut existing.definition_summary);
            existing.dependencies.clone_from(&dependencies);
        } else {
            report.placeholders.push(CompatibilityPlaceholder {
                label: label.to_owned(),
                source_type: "command".to_owned(),
                definition_summary: definition_summary.to_owned(),
                dependencies: dependencies.clone(),
            });
        }
    }
}

fn command_dependencies(input: roxmltree::Node<'_, '_>) -> Vec<String> {
    let mut dependencies = Vec::new();
    for index in 0..16 {
        let key = format!("a{index}");
        let Some(value) = input.attribute(key.as_str()) else {
            break;
        };
        if let Some(label) = xml_label(value) {
            dependencies.push(label.to_string());
        }
    }
    dependencies
}

fn xml_label(value: &str) -> Option<Label> {
    Label::parse(value).ok()
}

fn xml_number(node: &roxmltree::Node<'_, '_>, attribute: &str) -> Result<f64, ImportError> {
    node.attribute(attribute)
        .ok_or_else(|| ImportError::Archive(format!("missing coordinate `{attribute}`")))?
        .parse()
        .map_err(|_| ImportError::Project(ProjectError::Number(attribute.to_owned())))
}
