use geodesic_core::{GeoCommand, PolarConicMode};

use crate::ScriptError;

use super::parse::script_label;

pub(super) fn parse_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        ["geo::polar_conic", object, reference, target, mode] => Ok(GeoCommand::AddPolarConic {
            label: script_label(object)?,
            reference: script_label(reference)?,
            target: script_label(target)?,
            mode: PolarConicMode::parse(mode)
                .ok_or_else(|| ScriptError::Invalid(source.to_owned()))?,
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

pub(super) fn steel_form(fields: &[&str]) -> Result<String, ScriptError> {
    match fields {
        ["geo::polar_conic", object, reference, target, mode]
            if PolarConicMode::parse(mode).is_some() =>
        {
            Ok(format!(
                r#"(geo::polar_conic "{object}" "{reference}" "{target}" "{mode}")"#,
            ))
        }
        _ => Err(ScriptError::Invalid(fields.join(" "))),
    }
}
