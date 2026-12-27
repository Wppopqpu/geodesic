use geodesic_core::Label;

use super::{MarkError, MarkRelation, MarkRow, merged_marks};
use crate::{Project, ProjectError};

/// Merged mark rows for one object, in relation order.
#[must_use]
pub fn mark_rows(project: &Project, object: &Label) -> Vec<MarkRow> {
    merged_marks(project)
        .into_iter()
        .filter_map(|(relation, origin)| {
            let involves_object = match &relation {
                MarkRelation::Incidence(key) => &key.track == object || &key.point == object,
                MarkRelation::Tangency { tangent, conic } => tangent == object || conic == object,
            };
            involves_object.then_some(MarkRow { relation, origin })
        })
        .collect()
}

/// Validates that every explicit mark references an existing object.
///
/// Shadowed explicit marks are tolerated: the automatic mark wins in the
/// merged view and the explicit entry can be removed from the panel.
///
/// # Errors
///
/// Returns [`ProjectError::Invalid`] for a dangling track or point label.
pub fn validate_marks(project: &Project) -> Result<(), ProjectError> {
    for relation in project.marks.keys() {
        let labels = match relation {
            MarkRelation::Incidence(key) => [&key.track, &key.point],
            MarkRelation::Tangency { tangent, conic } => [tangent, conic],
        };
        for label in labels {
            project
                .construction
                .contains_label(label)
                .then_some(())
                .ok_or_else(|| MarkError::UnknownLabel(label.clone()))
                .map_err(|error| error.to_string())
                .map_err(ProjectError::Invalid)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use geodesic_core::{GeoCommand, Label, ProjectiveLine, ProjectivePoint};

    use super::mark_rows;
    use crate::Project;
    use crate::mark::{MarkKind, MarkOrigin, MarkRelation, MarkRow, apply_mark_command};

    fn label(value: &str) -> Label {
        Label::parse(value).expect("label")
    }

    fn add_point(project: &mut Project, name: &str, x: f64, y: f64) {
        project
            .construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }

    fn circle_project() -> Project {
        let mut project = Project::default();
        add_point(&mut project, "O", 0.0, 0.0);
        add_point(&mut project, "A", 1.0, 0.0);
        add_point(&mut project, "P", 2.0, 0.0);
        project
            .construction
            .apply(GeoCommand::AddCircleCenterPoint {
                label: label("circle"),
                center: label("O"),
                point: label("A"),
            })
            .expect("circle");
        project
    }

    #[test]
    fn mark_rows_include_automatic_tangency() {
        let mut project = circle_project();
        project
            .construction
            .apply(GeoCommand::AddTangentFromPoint {
                label: label("tangent"),
                point: label("P"),
                conic: label("circle"),
                index: 1,
            })
            .expect("tangent");

        let rows = mark_rows(&project, &label("tangent"));
        assert!(rows.contains(&MarkRow {
            relation: MarkRelation::tangency(label("tangent"), label("circle")),
            origin: MarkOrigin::Automatic,
        }));
    }

    #[test]
    fn mark_rows_include_explicit_tangency() {
        let mut project = circle_project();
        project
            .construction
            .apply(GeoCommand::AddLine {
                label: label("manual_tangent"),
                line: ProjectiveLine::new(0.0.into(), 1.0.into(), (-1.0).into()).expect("line"),
            })
            .expect("line");
        apply_mark_command(
            &mut project,
            crate::mark::MarkCommand::AddTangency {
                tangent: label("manual_tangent"),
                conic: label("circle"),
                kind: MarkKind::Trivial,
            },
        )
        .expect("explicit tangency");

        assert_eq!(
            mark_rows(&project, &label("manual_tangent")),
            vec![MarkRow {
                relation: MarkRelation::tangency(label("manual_tangent"), label("circle")),
                origin: MarkOrigin::Explicit(MarkKind::Trivial),
            },],
        );
    }

    #[test]
    fn automatic_tangency_shadows_explicit_tangency_in_rows() {
        let mut project = circle_project();
        project
            .construction
            .apply(GeoCommand::AddTangentFromPoint {
                label: label("tangent"),
                point: label("P"),
                conic: label("circle"),
                index: 1,
            })
            .expect("tangent");
        let relation = MarkRelation::tangency(label("tangent"), label("circle"));
        project.marks.insert(relation.clone(), MarkKind::Ignored);

        let rows = mark_rows(&project, &label("circle"));
        assert!(rows.contains(&MarkRow {
            relation,
            origin: MarkOrigin::Automatic,
        }));
        assert_eq!(
            rows.iter()
                .filter(|row| {
                    row.relation == MarkRelation::tangency(label("tangent"), label("circle"))
                })
                .count(),
            1,
        );
    }

    #[test]
    fn mark_rows_include_tangent_at_point() {
        let mut project = circle_project();
        project
            .construction
            .apply(GeoCommand::AddTangentAtPoint {
                label: label("tangent"),
                point: label("A"),
                conic: label("circle"),
            })
            .expect("tangent at point");

        let point_rows = mark_rows(&project, &label("A"));
        assert!(point_rows.contains(&MarkRow {
            relation: MarkRelation::incidence(label("circle"), label("A")),
            origin: MarkOrigin::Automatic,
        }));
        assert!(point_rows.contains(&MarkRow {
            relation: MarkRelation::incidence(label("tangent"), label("A")),
            origin: MarkOrigin::Automatic,
        }));
        let tangent_rows = mark_rows(&project, &label("tangent"));
        assert!(tangent_rows.contains(&MarkRow {
            relation: MarkRelation::tangency(label("tangent"), label("circle")),
            origin: MarkOrigin::Automatic,
        }));
    }
}
