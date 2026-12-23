use std::fmt::Write;

use geodesic_core::TransformDefinition;
use geodesic_document::ProjectError;

use super::values::{list, parse_label, symbol};

pub(super) fn parse_transform(value: &lexpr::Value) -> Result<TransformDefinition, ProjectError> {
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
pub(super) fn write_transform(output: &mut String, transform: &TransformDefinition) {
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
