use std::collections::{BTreeMap, BTreeSet};

use geodesic_core::{Construction, Label, ObjectDefinition};

use crate::{MarkKind, MarkRelation};

/// Canvas display settings persisted with the project.
///
/// The grid and axes are opt-in per project, so both default to hidden.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CanvasSettings {
    /// Whether the background coordinate grid is drawn.
    pub grid: bool,
    /// Whether the coordinate axes and their tick labels are drawn.
    pub axes: bool,
}

/// A complete persisted project document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    /// The geometric construction.
    pub construction: Construction,
    /// Canvas display settings shared by the desktop canvas and SVG export.
    pub canvas: CanvasSettings,
    /// Explicit application-owned script sections. They are data until dispatched.
    pub scripts: Vec<Script>,
    /// Complete concrete styles or named fallback references indexed by object label.
    pub object_styles: BTreeMap<Label, StyleBinding>,
    /// Display-only LaTeX captions indexed by object label.
    ///
    /// A caption never changes the [`Label`], which remains the canonical
    /// object identity.
    pub captions: BTreeMap<Label, String>,
    /// Explicit user-authored marks indexed by track and point.
    ///
    /// Incidence marks implied by construction dependencies are recomputed at
    /// runtime and are never stored here.
    pub marks: BTreeMap<MarkRelation, MarkKind>,
    /// Objects hidden on the canvas and in exports.
    ///
    /// Visibility is a document property: hidden objects keep their
    /// construction, style, caption, and marks.
    pub hidden: BTreeSet<Label>,
    /// Named complete styles or fallback references.
    pub style_presets: BTreeMap<Label, StyleBinding>,
    /// The named default style for each visual category.
    pub category_presets: BTreeMap<StyleCategory, Label>,
}

/// Visual categories with independently configurable named defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StyleCategory {
    /// Points, intersections, and constrained points.
    Point,
    /// Lines and bounded straight loci.
    Line,
    /// Circles and other projective conics.
    Conic,
    /// Filled polygon regions.
    Polygon,
}

impl StyleCategory {
    /// Classifies an object definition for default-style lookup.
    #[allow(
        clippy::match_same_arms,
        reason = "A transformed object's fallback is explicit; for_label resolves its source category."
    )]
    #[must_use]
    pub const fn for_definition(definition: &ObjectDefinition) -> Self {
        match definition {
            ObjectDefinition::FreePoint(_)
            | ObjectDefinition::Intersection { .. }
            | ObjectDefinition::RemainingIntersection { .. }
            | ObjectDefinition::Midpoint { .. }
            | ObjectDefinition::TriangleCenter { .. }
            | ObjectDefinition::EtcCenter { .. }
            | ObjectDefinition::PerpendicularFoot { .. }
            | ObjectDefinition::PointOnLocus { .. }
            | ObjectDefinition::ConicCenter { .. }
            | ObjectDefinition::PoleFromLine { .. }
            | ObjectDefinition::TangentPoint { .. }
            | ObjectDefinition::RegularPolygonVertex { .. } => Self::Point,
            ObjectDefinition::FreeLine(_)
            | ObjectDefinition::LineThrough { .. }
            | ObjectDefinition::PolarFromPoint { .. }
            | ObjectDefinition::TangentAtPoint { .. }
            | ObjectDefinition::TangentFromPoint { .. }
            | ObjectDefinition::CommonTangent { .. }
            | ObjectDefinition::RemainingTangentFromPoint { .. }
            | ObjectDefinition::RemainingCommonTangent { .. }
            | ObjectDefinition::ParallelThrough { .. }
            | ObjectDefinition::PerpendicularThrough { .. }
            | ObjectDefinition::Segment { .. }
            | ObjectDefinition::Ray { .. }
            | ObjectDefinition::Vector { .. }
            | ObjectDefinition::PerpendicularBisector { .. }
            | ObjectDefinition::AngleBisector { .. }
            | ObjectDefinition::LineAngleBisector { .. } => Self::Line,
            ObjectDefinition::CircleCenterPoint { .. }
            | ObjectDefinition::CircleDiameter { .. }
            | ObjectDefinition::CircleCenterRadius { .. }
            | ObjectDefinition::CircleThreePoints { .. }
            | ObjectDefinition::ConicFivePoints { .. }
            | ObjectDefinition::EllipseFociPoint { .. }
            | ObjectDefinition::HyperbolaFociPoint { .. }
            | ObjectDefinition::ParabolaFocusDirectrix { .. }
            | ObjectDefinition::PolarConic { .. }
            | ObjectDefinition::CircularArc { .. }
            | ObjectDefinition::CircularSector { .. }
            | ObjectDefinition::Semicircle { .. } => Self::Conic,
            ObjectDefinition::FilledPolygon { .. }
            | ObjectDefinition::RegularPolygon { .. }
            | ObjectDefinition::PolygonArea { .. }
            | ObjectDefinition::TranslatedPolygon { .. } => Self::Polygon,
            // A transformed object takes its source's category; callers with
            // the construction use [`Self::for_label`].
            ObjectDefinition::Transformed { .. } => Self::Point,
        }
    }

    /// Classifies a labelled object, following transform sources to their input.
    #[must_use]
    pub fn for_label(construction: &Construction, label: &Label) -> Option<Self> {
        let mut current = label.clone();
        let mut visited = BTreeSet::new();
        while visited.insert(current.clone()) {
            if construction.is_builtin(&current) {
                return None;
            }
            let definition = construction.definition(&current)?;
            match definition {
                ObjectDefinition::Transformed { object, .. } => current = object.clone(),
                other => return Some(Self::for_definition(other)),
            }
        }
        None
    }
}

/// A style is exactly a concrete complete value or a named fallback reference.
#[derive(Clone, Debug, PartialEq)]
pub enum StyleBinding {
    /// Every visual property is explicitly stored on this style.
    Concrete(ObjectStyle),
    /// Resolve all properties through a named style.
    Fallback(Label),
}

/// Persisted visual properties shared by point and line renderers.
///
/// Lengths are PostScript points, matching the constants in
/// [`crate::flandre`]. The canvas converts them to screen pixels and the SVG
/// adapter converts them to view-box units.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectStyle {
    /// CSS-compatible RGB hex color.
    pub color: String,
    /// Point marker diameter in PostScript points.
    pub point_diameter: f64,
    /// Straight-locus stroke width in PostScript points.
    pub line_width: f64,
    /// Opacity in the closed range zero through one.
    pub opacity: f64,
    /// Point marker shape.
    pub point_shape: PointShape,
    /// Stroke pattern for straight loci.
    pub line_pattern: LinePattern,
}

/// Supported point marker shapes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointShape {
    #[default]
    Circle,
    Square,
    Diamond,
    Triangle,
}

/// Supported straight-locus stroke patterns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LinePattern {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

impl Default for ObjectStyle {
    fn default() -> Self {
        Self {
            color: crate::flandre::PLUM.to_owned(),
            point_diameter: crate::flandre::DEFAULT_POINT_DIAMETER_BP,
            line_width: crate::flandre::DEFAULT_LINE_WIDTH_BP,
            opacity: crate::flandre::OPACITY,
            point_shape: PointShape::Circle,
            line_pattern: LinePattern::Solid,
        }
    }
}

impl ObjectStyle {
    /// Returns the flandre-derived default appearance for a visual category.
    #[must_use]
    pub fn default_for(category: StyleCategory) -> Self {
        match category {
            StyleCategory::Conic => Self {
                color: crate::flandre::ROSE.to_owned(),
                line_width: crate::flandre::DEFAULT_HIGHLIGHT_LINE_WIDTH_BP,
                ..Self::default()
            },
            StyleCategory::Point | StyleCategory::Line | StyleCategory::Polygon => Self::default(),
        }
    }
}

/// A script attached to a named application event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    /// Event name, for example `on_open`.
    pub event: String,
    /// Steel source code.
    pub source: String,
}

/// A read-only representation of an unsupported `GeoGebra` object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompatibilityPlaceholder {
    /// Source object label.
    pub label: String,
    /// Source object type.
    pub source_type: String,
    /// Human-readable source definition summary.
    pub definition_summary: String,
    /// Known source dependencies.
    pub dependencies: Vec<String>,
}

/// Structured results of a lossy `.ggb` import.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompatibilityReport {
    /// Number of natively converted objects.
    pub converted: usize,
    /// Objects retained as read-only placeholders.
    pub placeholders: Vec<CompatibilityPlaceholder>,
    /// Legacy `GGBScript` is always ignored by this release.
    pub ignored_ggb_script: bool,
}

/// Failure while reading, validating, or mutating a project document.
#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    /// The S-expression source cannot be parsed or validated.
    #[error("invalid project document: {0}")]
    Invalid(String),
    /// A validated command could not be applied.
    #[error(transparent)]
    Command(#[from] geodesic_core::CommandError),
    /// A coordinate cannot be represented as a finite number.
    #[error("invalid numeric coordinate `{0}`")]
    Number(String),
}

impl Project {
    /// Returns whether an object is shown on the canvas and in exports.
    #[must_use]
    pub fn is_visible(&self, label: &Label) -> bool {
        !self.hidden.contains(label)
    }

    /// Shows or hides an object, returning whether the state changed.
    ///
    /// Built-in objects are always visible and cannot be hidden.
    pub fn set_visible(&mut self, label: &Label, visible: bool) -> bool {
        if !visible && self.construction.is_builtin(label) {
            return false;
        }
        if visible {
            self.hidden.remove(label)
        } else {
            self.hidden.insert(label.clone())
        }
    }
}

/// Validates that every hidden label exists in the construction.
///
/// # Errors
///
/// Returns [`ProjectError::Invalid`] for an unknown label.
pub fn validate_visibility(project: &Project) -> Result<(), ProjectError> {
    for label in &project.hidden {
        if project.construction.is_builtin(label) {
            return Err(ProjectError::Invalid(format!(
                "built-in object `{label}` cannot be hidden",
            )));
        }
        if !project.construction.contains_label(label) {
            return Err(ProjectError::Invalid(format!(
                "hidden object `{label}` does not exist",
            )));
        }
    }
    Ok(())
}

/// Drops per-object document data whose object is no longer constructed.
///
/// Styles, captions and hidden flags are kept only for surviving labels, and a
/// mark only when both its track and its point survive. Presets are shared
/// resources rather than object data, so they are left alone.
pub fn prune_removed_object_data(project: &mut Project) {
    let construction = &project.construction;
    project
        .object_styles
        .retain(|label, _| construction.contains_label(label));
    project
        .captions
        .retain(|label, _| construction.contains_label(label));
    project
        .hidden
        .retain(|label| construction.contains_label(label));
    project.marks.retain(|relation, _| match relation {
        MarkRelation::Incidence(key) => {
            construction.contains_label(&key.track) && construction.contains_label(&key.point)
        }
        MarkRelation::Tangency { tangent, conic } => {
            construction.contains_label(tangent) && construction.contains_label(conic)
        }
    });
}

#[cfg(test)]
mod tests {
    use geodesic_core::{GeoCommand, Label, ProjectivePoint};

    use super::{CanvasSettings, Project, prune_removed_object_data};
    use crate::{MarkKind, MarkRelation, StyleBinding};

    fn label(name: &str) -> Label {
        Label::parse(name).expect("label")
    }

    /// A project where `AB` depends on `A`, each object carries style,
    /// caption and mark data, and `C` is hidden.
    fn styled_project() -> Project {
        let mut project = Project::default();
        for (name, x) in [("A", 0.0), ("B", 1.0), ("C", 2.0)] {
            project
                .construction
                .apply(GeoCommand::AddPoint {
                    label: label(name),
                    point: ProjectivePoint::real_affine(x, 0.0),
                })
                .expect("point");
        }
        project
            .construction
            .apply(GeoCommand::AddLineThrough {
                label: label("AB"),
                first: label("A"),
                second: label("B"),
            })
            .expect("line");

        for name in ["A", "AB", "C"] {
            project
                .object_styles
                .insert(label(name), StyleBinding::Fallback(label("preset")));
            project
                .captions
                .insert(label(name), format!("caption {name}"));
        }
        project.hidden.insert(label("C"));
        for (track, point) in [("AB", "C"), ("AB", "A")] {
            project.marks.insert(
                MarkRelation::incidence(label(track), label(point)),
                MarkKind::Ordinary,
            );
        }
        project
    }

    #[test]
    fn pruning_removed_objects_keeps_surviving_data() {
        let mut project = styled_project();
        project
            .construction
            .apply(GeoCommand::Remove { label: label("A") })
            .expect("remove");
        prune_removed_object_data(&mut project);

        assert!(!project.construction.contains_label(&label("A")));
        assert!(
            !project.construction.contains_label(&label("AB")),
            "the dependent line is removed with its point",
        );
        assert_eq!(
            project.object_styles.keys().cloned().collect::<Vec<_>>(),
            vec![label("C")],
        );
        assert_eq!(
            project.captions.keys().cloned().collect::<Vec<_>>(),
            vec![label("C")],
        );
        assert!(project.hidden.contains(&label("C")));
        assert_eq!(project.hidden.len(), 1);
        assert!(
            project.marks.is_empty(),
            "marks referencing a removed track or point are dropped",
        );
    }

    #[test]
    fn canvas_starts_without_grid_or_axes() {
        let canvas = CanvasSettings::default();
        assert!(!canvas.grid, "the grid must be hidden by default");
        assert!(!canvas.axes, "the axes must be hidden by default");
    }

    #[test]
    fn explicit_canvas_settings_differ_from_the_default() {
        assert_ne!(
            CanvasSettings {
                grid: true,
                axes: true,
            },
            CanvasSettings::default(),
        );
    }
}
