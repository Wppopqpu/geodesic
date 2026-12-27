use crate::steel::validate_with_steel;
use crate::{ScriptError, ScriptLimits};
use geodesic_core::Construction;

mod parse;
mod polar_conic;
mod steel;
mod steel_forms;

/// Executes registered `geo::point` commands incrementally; prior commands persist on failure.
///
/// This adapter deliberately exposes no host I/O primitives.
///
/// # Errors
///
/// Returns an error for malformed forms, rejected commands, or exhausted limits.
pub fn dispatch(
    source: &str,
    construction: &mut Construction,
    limits: ScriptLimits,
) -> Result<usize, ScriptError> {
    if source.len() > limits.max_source_bytes {
        return Err(ScriptError::SourceLimit);
    }
    validate_nesting(source, limits.max_nesting_depth)?;
    let mut applied = 0;
    for form in source.split(')').filter(|form| !form.trim().is_empty()) {
        if applied == limits.max_commands {
            return Err(ScriptError::Limit);
        }
        let fields: Vec<_> = form
            .trim()
            .trim_start_matches('(')
            .split_whitespace()
            .collect();
        let command = parse::parse_command(&fields, form.trim(), construction)?;
        validate_with_steel(steel_forms::steel_form(&fields)?)?;
        construction.apply(command)?;
        applied += 1;
    }
    Ok(applied)
}

pub(super) fn validate_nesting(source: &str, maximum: usize) -> Result<(), ScriptError> {
    let mut depth = 0_usize;
    for character in source.chars() {
        match character {
            '(' => {
                depth += 1;
                if depth > maximum {
                    return Err(ScriptError::NestingLimit);
                }
            }
            ')' => depth = depth.checked_sub(1).ok_or(ScriptError::UnbalancedSource)?,
            _ => {}
        }
    }
    if depth == 0 {
        Ok(())
    } else {
        Err(ScriptError::UnbalancedSource)
    }
}
