use std::collections::BTreeSet;

use geodesic_core::{GeoCommand, Label};

use crate::{ObjectStyle, Project, ProjectError, StyleBinding, StyleCategory};

/// Returns the complete resolved style for an object.
///
/// Missing, cyclic, and stale fallback references safely resolve to the relevant
/// category default; mutation APIs should reject creating such references.
#[must_use]
pub fn effective_style(project: &Project, label: &Label) -> ObjectStyle {
    let category = project
        .construction
        .definitions()
        .find_map(|(candidate, definition)| {
            (candidate == label).then_some(StyleCategory::for_definition(definition))
        })
        .unwrap_or(StyleCategory::Point);
    let fallback = project.category_presets.get(&category);
    let binding = project
        .object_styles
        .get(label)
        .or_else(|| fallback.and_then(|preset| project.style_presets.get(preset)));
    resolve_binding(project, binding, &mut BTreeSet::new())
        .unwrap_or_else(|| ObjectStyle::default_for(category))
}

/// Validates that every fallback target exists and named fallback chains are acyclic.
///
/// Object styles may reference only named styles. Category defaults likewise
/// reference named styles, so every resolved appearance remains complete.
///
/// # Errors
///
/// Returns [`ProjectError::Invalid`] for a dangling reference or a cycle.
pub fn validate_style_references(project: &Project) -> Result<(), ProjectError> {
    for binding in project.object_styles.values() {
        validate_binding_target(project, binding)?;
    }
    for preset in project.category_presets.values() {
        if !project.style_presets.contains_key(preset) {
            return Err(ProjectError::Invalid(format!(
                "unknown style preset `{preset}`"
            )));
        }
    }
    for label in project.style_presets.keys() {
        let mut visiting = BTreeSet::new();
        validate_preset_chain(project, label, &mut visiting)?;
    }
    Ok(())
}

fn validate_binding_target(project: &Project, binding: &StyleBinding) -> Result<(), ProjectError> {
    if let StyleBinding::Fallback(label) = binding
        && !project.style_presets.contains_key(label)
    {
        return Err(ProjectError::Invalid(format!(
            "unknown style preset `{label}`"
        )));
    }
    Ok(())
}

fn validate_preset_chain(
    project: &Project,
    label: &Label,
    visiting: &mut BTreeSet<Label>,
) -> Result<(), ProjectError> {
    if !visiting.insert(label.clone()) {
        return Err(ProjectError::Invalid(format!(
            "style fallback cycle at `{label}`"
        )));
    }
    let binding = project
        .style_presets
        .get(label)
        .ok_or_else(|| ProjectError::Invalid(format!("unknown style preset `{label}`")))?;
    if let StyleBinding::Fallback(target) = binding {
        validate_preset_chain(project, target, visiting)?;
    }
    visiting.remove(label);
    Ok(())
}

fn resolve_binding(
    project: &Project,
    binding: Option<&StyleBinding>,
    visited: &mut BTreeSet<Label>,
) -> Option<ObjectStyle> {
    match binding? {
        StyleBinding::Concrete(style) => Some(style.clone()),
        StyleBinding::Fallback(label) if visited.insert(label.clone()) => {
            resolve_binding(project, project.style_presets.get(label), visited)
        }
        StyleBinding::Fallback(_) => None,
    }
}

/// Applies a validated core command to a complete project.
///
/// # Errors
///
/// Returns command validation failures without changing the project.
pub fn apply_command(
    project: &mut Project,
    command: GeoCommand,
) -> Result<(), geodesic_core::CommandError> {
    project.construction.apply(command)
}

/// Returns the preset that finally supplies `label`'s style, if any.
///
/// The object's own binding wins; without one, the default preset of its
/// visual category supplies the style. A direct concrete style has no preset.
/// Fallback chains resolve to the concrete preset at their end; missing or
/// cyclic chains return `None`.
#[must_use]
pub fn resolved_style_preset(project: &Project, label: &Label) -> Option<Label> {
    if let Some(binding) = project.object_styles.get(label) {
        return match binding {
            StyleBinding::Fallback(target) => resolved_preset(project, target),
            StyleBinding::Concrete(_) => None,
        };
    }
    let category = project
        .construction
        .definitions()
        .find_map(|(candidate, definition)| {
            (candidate == label).then_some(StyleCategory::for_definition(definition))
        })
        .unwrap_or(StyleCategory::Point);
    resolved_preset(project, project.category_presets.get(&category)?)
}

/// Returns the concrete preset at the end of `preset`'s fallback chain.
fn resolved_preset(project: &Project, preset: &Label) -> Option<Label> {
    let mut current = preset.clone();
    let mut visited = BTreeSet::new();
    while visited.insert(current.clone()) {
        match project.style_presets.get(&current)? {
            StyleBinding::Fallback(next) => current = next.clone(),
            StyleBinding::Concrete(_) => return Some(current),
        }
    }
    None
}

/// Renames a style preset and every reference to it.
///
/// Returns `false` without changing the project when `from` does not exist or
/// `to` is already a preset name.
pub fn rename_style_preset(project: &mut Project, from: &Label, to: &Label) -> bool {
    if from == to
        || !project.style_presets.contains_key(from)
        || project.style_presets.contains_key(to)
    {
        return false;
    }
    let Some(binding) = project.style_presets.remove(from) else {
        return false;
    };
    project.style_presets.insert(to.clone(), binding);
    for binding in project.object_styles.values_mut() {
        if let StyleBinding::Fallback(target) = binding
            && target == from
        {
            *target = to.clone();
        }
    }
    for binding in project.style_presets.values_mut() {
        if let StyleBinding::Fallback(target) = binding
            && target == from
        {
            *target = to.clone();
        }
    }
    for target in project.category_presets.values_mut() {
        if target == from {
            *target = to.clone();
        }
    }
    true
}

/// Deletes a style preset and every binding that would dangle without it.
pub fn delete_style_preset(project: &mut Project, name: &Label) {
    let mut removed = BTreeSet::from([name.clone()]);
    loop {
        let dangling: Vec<Label> = project
            .style_presets
            .iter()
            .filter_map(|(label, binding)| match binding {
                StyleBinding::Fallback(target)
                    if removed.contains(target) && !removed.contains(label) =>
                {
                    Some(label.clone())
                }
                StyleBinding::Fallback(_) | StyleBinding::Concrete(_) => None,
            })
            .collect();
        if dangling.is_empty() {
            break;
        }
        removed.extend(dangling);
    }
    for label in &removed {
        project.style_presets.remove(label);
    }
    project.object_styles.retain(|_, binding| match binding {
        StyleBinding::Fallback(target) => !removed.contains(target),
        StyleBinding::Concrete(_) => true,
    });
    project
        .category_presets
        .retain(|_, target| !removed.contains(target));
}
