use crate::{CommandError, Label};

use super::super::{Construction, GeoCommand, ObjectDefinition};

impl Construction {
    /// Applies a command that creates intersection points.
    pub(super) fn apply_intersections(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddIntersection {
                label,
                first,
                second,
                branch,
            } => self.add_intersection(label, first, second, branch),
            GeoCommand::AddIntersections {
                labels,
                first,
                second,
            } => self.add_intersections(labels, &first, &second),
            GeoCommand::AddRemainingIntersection {
                label,
                first,
                second,
                excluded,
                index,
            } => self.add_remaining_intersection(label, first, second, excluded, index),
            GeoCommand::AddRemainingIntersections {
                labels,
                first,
                second,
                excluded,
            } => self.add_remaining_intersections(labels, &first, &second, &excluded),
            _ => unreachable!("apply_intersections receives only intersection commands"),
        }
    }

    fn add_intersection(
        &mut self,
        label: Label,
        first: Label,
        second: Label,
        branch: u32,
    ) -> Result<(), CommandError> {
        let maximum = self.intersection_branch_limit(&first, &second)?;
        if branch == 0 || branch > maximum {
            return Err(CommandError::InvalidIntersectionBranch {
                label,
                branch,
                maximum,
            });
        }
        self.insert(
            label,
            ObjectDefinition::Intersection {
                first,
                second,
                branch,
            },
        )
    }

    fn add_intersections(
        &mut self,
        labels: Vec<Label>,
        first: &Label,
        second: &Label,
    ) -> Result<(), CommandError> {
        let maximum = self.intersection_branch_limit(first, second)?;
        Self::check_intersection_count(&labels, maximum)?;
        self.check_intersection_label_conflicts(&labels)?;
        for (offset, label) in labels.into_iter().enumerate() {
            let branch = u32::try_from(offset + 1).unwrap_or(u32::MAX);
            self.definitions.insert(
                label,
                ObjectDefinition::Intersection {
                    first: first.clone(),
                    second: second.clone(),
                    branch,
                },
            );
        }
        Ok(())
    }

    fn add_remaining_intersection(
        &mut self,
        label: Label,
        first: Label,
        second: Label,
        excluded: Vec<Label>,
        index: u32,
    ) -> Result<(), CommandError> {
        let maximum = self.intersection_branch_limit(&first, &second)?;
        if index == 0 || index > maximum {
            return Err(CommandError::InvalidRemainingIndex {
                label,
                index,
                maximum,
            });
        }
        self.require_points(&excluded)?;
        self.insert(
            label,
            ObjectDefinition::RemainingIntersection {
                first,
                second,
                excluded,
                index,
            },
        )
    }

    fn add_remaining_intersections(
        &mut self,
        labels: Vec<Label>,
        first: &Label,
        second: &Label,
        excluded: &[Label],
    ) -> Result<(), CommandError> {
        let maximum = self.intersection_branch_limit(first, second)?;
        Self::check_intersection_count(&labels, maximum)?;
        self.require_points(excluded)?;
        self.check_intersection_label_conflicts(&labels)?;
        for (offset, label) in labels.into_iter().enumerate() {
            let index = u32::try_from(offset + 1).unwrap_or(u32::MAX);
            self.definitions.insert(
                label,
                ObjectDefinition::RemainingIntersection {
                    first: first.clone(),
                    second: second.clone(),
                    excluded: excluded.to_vec(),
                    index,
                },
            );
        }
        Ok(())
    }

    fn check_intersection_count(labels: &[Label], maximum: u32) -> Result<(), CommandError> {
        let count = u32::try_from(labels.len()).unwrap_or(u32::MAX);
        if labels.is_empty() || count > maximum {
            return Err(CommandError::InvalidIntersectionLabels {
                count: labels.len(),
                expected: maximum,
            });
        }
        Ok(())
    }

    fn check_intersection_label_conflicts(&self, labels: &[Label]) -> Result<(), CommandError> {
        let mut unique = std::collections::BTreeSet::new();
        for label in labels {
            if !unique.insert(label) || self.contains_label(label) {
                return Err(CommandError::DuplicateLabel {
                    label: label.clone(),
                });
            }
        }
        Ok(())
    }
}
