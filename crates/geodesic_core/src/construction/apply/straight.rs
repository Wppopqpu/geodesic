use crate::{CommandError, Label};

use super::super::{Construction, GeoCommand, LineAngleBisectorBranch, ObjectDefinition};

impl Construction {
    /// Applies a command that builds a line from points or an angle bisector.
    pub(super) fn apply_straight_points(
        &mut self,
        command: GeoCommand,
    ) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddLineThrough {
                label,
                first,
                second,
            } => {
                self.require_points([&first, &second])?;
                self.insert(label, ObjectDefinition::LineThrough { first, second })
            }
            GeoCommand::AddAngleBisector {
                label,
                first,
                vertex,
                second,
            } => {
                self.require_real_affine_points([&first, &vertex, &second])?;
                self.insert(
                    label,
                    ObjectDefinition::AngleBisector {
                        first,
                        vertex,
                        second,
                    },
                )
            }
            _ => unreachable!("apply_straight_points receives only point-based line commands"),
        }
    }

    /// Applies a command that builds a bounded object from affine points.
    pub(super) fn apply_real_affine_points(
        &mut self,
        command: GeoCommand,
    ) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddSegment { label, start, end } => {
                self.require_real_affine_points([&start, &end])?;
                self.insert(label, ObjectDefinition::Segment { start, end })
            }
            GeoCommand::AddRay {
                label,
                origin,
                through,
            } => {
                self.require_real_affine_points([&origin, &through])?;
                self.insert(label, ObjectDefinition::Ray { origin, through })
            }
            GeoCommand::AddVector { label, start, end } => {
                self.require_real_affine_points([&start, &end])?;
                self.insert(label, ObjectDefinition::Vector { start, end })
            }
            GeoCommand::AddMidpoint {
                label,
                first,
                second,
            } => {
                self.require_real_affine_points([&first, &second])?;
                self.insert(label, ObjectDefinition::Midpoint { first, second })
            }
            GeoCommand::AddPerpendicularBisector {
                label,
                first,
                second,
            } => {
                self.require_real_affine_points([&first, &second])?;
                self.insert(
                    label,
                    ObjectDefinition::PerpendicularBisector { first, second },
                )
            }
            _ => unreachable!("apply_real_affine_points receives only bounded commands"),
        }
    }

    pub(super) fn apply_triangle_centers(
        &mut self,
        command: GeoCommand,
    ) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddTriangleCenter {
                label,
                first,
                second,
                third,
                weights,
            } => self.add_triangle_center(label, first, second, third, weights),
            GeoCommand::AddEtcCenter {
                label,
                id,
                first,
                second,
                third,
            } => self.add_etc_center(
                label,
                id,
                first,
                second,
                third,
                crate::Extraversion::Central,
            ),
            GeoCommand::AddEtcCenterExtraversion {
                label,
                id,
                first,
                second,
                third,
                mode,
            } => self.add_etc_center(label, id, first, second, third, mode),
            _ => unreachable!("apply_triangle_centers receives only triangle centers"),
        }
    }

    fn add_etc_center(
        &mut self,
        label: Label,
        id: u32,
        first: Label,
        second: Label,
        third: Label,
        mode: crate::Extraversion,
    ) -> Result<(), CommandError> {
        self.require_points([&first, &second, &third])?;
        super::super::etc::catalog()
            .detail(id)
            .and_then(|detail| detail.validate())
            .map_err(|error| CommandError::InvalidEtcCenter {
                id,
                reason: error.to_string(),
            })?;
        self.insert(
            label,
            ObjectDefinition::EtcCenter {
                id,
                first,
                second,
                third,
                mode,
            },
        )
    }

    /// Applies a command that builds a line from other loci.
    pub(super) fn apply_straight_loci(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddParallelThrough { label, point, line } => {
                self.require_point(&point)?;
                self.require_supporting_line(&line)?;
                self.insert(label, ObjectDefinition::ParallelThrough { point, line })
            }
            GeoCommand::AddPerpendicularThrough { label, point, line } => {
                self.require_point(&point)?;
                self.require_supporting_line(&line)?;
                self.insert(
                    label,
                    ObjectDefinition::PerpendicularThrough { point, line },
                )
            }
            GeoCommand::AddPerpendicularFoot { label, point, line } => {
                self.require_point(&point)?;
                self.require_supporting_line(&line)?;
                self.insert(label, ObjectDefinition::PerpendicularFoot { point, line })
            }
            GeoCommand::AddLineAngleBisectors {
                first_label,
                second_label,
                first,
                second,
            } => self.add_line_angle_bisectors(first_label, second_label, first, second),
            GeoCommand::AddPointOnLocus {
                label,
                locus,
                parameter,
            } => {
                if !parameter.is_finite() {
                    return Err(CommandError::WrongObjectKind {
                        label,
                        expected: "finite locus parameter",
                    });
                }
                self.require_locus(&locus)?;
                self.insert(label, ObjectDefinition::PointOnLocus { locus, parameter })
            }
            _ => unreachable!("apply_straight_loci receives only locus-based line commands"),
        }
    }

    fn add_triangle_center(
        &mut self,
        label: Label,
        first: Label,
        second: Label,
        third: Label,
        weights: [f64; 3],
    ) -> Result<(), CommandError> {
        if !weights.iter().all(|weight| weight.is_finite()) {
            return Err(CommandError::WrongObjectKind {
                label,
                expected: "finite barycentric weights",
            });
        }
        self.require_real_affine_points([&first, &second, &third])?;
        self.insert(
            label,
            ObjectDefinition::TriangleCenter {
                first,
                second,
                third,
                weights,
            },
        )
    }

    fn add_line_angle_bisectors(
        &mut self,
        first_label: Label,
        second_label: Label,
        first: Label,
        second: Label,
    ) -> Result<(), CommandError> {
        if first_label == second_label {
            return Err(CommandError::DuplicateLabel { label: first_label });
        }
        self.require_supporting_line(&first)?;
        self.require_supporting_line(&second)?;
        for label in [&first_label, &second_label] {
            if self.contains_label(label) {
                return Err(CommandError::DuplicateLabel {
                    label: label.clone(),
                });
            }
        }
        let group = first_label.clone();
        self.definitions.insert(
            first_label.clone(),
            ObjectDefinition::LineAngleBisector {
                group: group.clone(),
                peer: second_label.clone(),
                first: first.clone(),
                second: second.clone(),
                branch: LineAngleBisectorBranch::Sum,
            },
        );
        self.definitions.insert(
            second_label,
            ObjectDefinition::LineAngleBisector {
                group,
                peer: first_label,
                first,
                second,
                branch: LineAngleBisectorBranch::Difference,
            },
        );
        Ok(())
    }
}
