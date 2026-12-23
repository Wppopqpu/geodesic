use crate::{CommandError, Label, ProjectiveLine, ProjectivePoint};

use super::super::{Construction, GeoCommand, ObjectDefinition};

impl Construction {
    /// Applies a command that only inserts or removes one definition.
    pub(super) fn apply_simple(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddPoint { label, point } => {
                self.insert(label, ObjectDefinition::FreePoint(point))
            }
            GeoCommand::AddLine { label, line } => {
                self.insert(label, ObjectDefinition::FreeLine(line))
            }
            GeoCommand::AddTransformed {
                label,
                object,
                transform,
            } => {
                if self.definition(&object).is_none() {
                    return Err(CommandError::UnknownLabel { label: object });
                }
                self.require_transform_dependencies(&transform)?;
                self.insert(label, ObjectDefinition::Transformed { object, transform })
            }
            GeoCommand::Remove { label } => self.remove_with_dependents(&label),
            _ => unreachable!("apply_simple receives only simple commands"),
        }
    }

    /// Applies a command that moves an existing free object.
    pub(super) fn apply_move(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::MovePoint { label, point } => self.move_free_point(label, point),
            GeoCommand::MoveLine { label, line } => self.move_free_line(label, line),
            GeoCommand::MovePointOnLocus { label, parameter } => match self
                .definitions
                .get_mut(&label)
            {
                Some(ObjectDefinition::PointOnLocus {
                    parameter: existing,
                    ..
                }) if parameter.is_finite() => {
                    *existing = parameter;
                    Ok(())
                }
                Some(ObjectDefinition::PointOnLocus { .. }) => Err(CommandError::WrongObjectKind {
                    label,
                    expected: "finite locus parameter",
                }),
                Some(_) => Err(CommandError::WrongObjectKind {
                    label,
                    expected: "point constrained to a locus",
                }),
                None => Err(CommandError::UnknownLabel { label }),
            },
            _ => unreachable!("apply_move receives only move commands"),
        }
    }

    fn move_free_point(
        &mut self,
        label: Label,
        point: ProjectivePoint,
    ) -> Result<(), CommandError> {
        if self.is_builtin(&label) {
            return Err(CommandError::ReservedLabel { label });
        }
        match self.definitions.get_mut(&label) {
            Some(ObjectDefinition::FreePoint(existing)) => {
                *existing = point;
                Ok(())
            }
            Some(_) => Err(CommandError::WrongObjectKind {
                label,
                expected: "free point",
            }),
            None => Err(CommandError::UnknownLabel { label }),
        }
    }

    fn move_free_line(&mut self, label: Label, line: ProjectiveLine) -> Result<(), CommandError> {
        if self.is_builtin(&label) {
            return Err(CommandError::ReservedLabel { label });
        }
        match self.definitions.get_mut(&label) {
            Some(ObjectDefinition::FreeLine(existing)) => {
                *existing = line;
                Ok(())
            }
            Some(_) => Err(CommandError::WrongObjectKind {
                label,
                expected: "free line",
            }),
            None => Err(CommandError::UnknownLabel { label }),
        }
    }
}
