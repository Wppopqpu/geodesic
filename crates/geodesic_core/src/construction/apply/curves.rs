use crate::{CommandError, Label};

use super::super::{Construction, GeoCommand, ObjectDefinition};

impl Construction {
    /// Applies a command that builds a circle.
    pub(super) fn apply_circle(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddCircleCenterPoint {
                label,
                center,
                point,
            } => {
                self.require_points([&center, &point])?;
                self.insert(label, ObjectDefinition::CircleCenterPoint { center, point })
            }
            GeoCommand::AddCircleDiameter {
                label,
                first,
                second,
            } => {
                self.require_points([&first, &second])?;
                self.insert(label, ObjectDefinition::CircleDiameter { first, second })
            }
            GeoCommand::AddCircleCenterRadius {
                label,
                center,
                radius,
            } => {
                self.require_point(&center)?;
                if !radius.is_finite() || radius <= crate::STANDARD_PRECISION {
                    return Err(CommandError::InvalidRadius { label });
                }
                self.insert(
                    label,
                    ObjectDefinition::CircleCenterRadius { center, radius },
                )
            }
            GeoCommand::AddCircleThreePoints {
                label,
                first,
                second,
                third,
            } => {
                self.require_points([&first, &second, &third])?;
                self.insert(
                    label,
                    ObjectDefinition::CircleThreePoints {
                        first,
                        second,
                        third,
                    },
                )
            }
            _ => unreachable!("apply_circle receives only circle commands"),
        }
    }

    /// Applies a command that builds a conic from points.
    pub(super) fn apply_conic_points(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddConicFivePoints {
                label,
                first,
                second,
                third,
                fourth,
                fifth,
            } => {
                self.require_points([&first, &second, &third, &fourth, &fifth])?;
                self.insert(
                    label,
                    ObjectDefinition::ConicFivePoints {
                        first,
                        second,
                        third,
                        fourth,
                        fifth,
                    },
                )
            }
            GeoCommand::AddEllipseFociPoint {
                label,
                first_focus,
                second_focus,
                point,
            } => self.insert_foci_conic(label, first_focus, second_focus, point, false),
            GeoCommand::AddHyperbolaFociPoint {
                label,
                first_focus,
                second_focus,
                point,
            } => self.insert_foci_conic(label, first_focus, second_focus, point, true),
            _ => unreachable!("apply_conic_points receives only point-defined conic commands"),
        }
    }

    fn insert_foci_conic(
        &mut self,
        label: Label,
        first_focus: Label,
        second_focus: Label,
        point: Label,
        hyperbola: bool,
    ) -> Result<(), CommandError> {
        self.require_points([&first_focus, &second_focus, &point])?;
        let definition = if hyperbola {
            ObjectDefinition::HyperbolaFociPoint {
                first_focus,
                second_focus,
                point,
            }
        } else {
            ObjectDefinition::EllipseFociPoint {
                first_focus,
                second_focus,
                point,
            }
        };
        self.insert(label, definition)
    }

    /// Applies a command that builds a conic from a focus pair or a center.
    #[cfg_attr(
        dylint_lib = "perfectionist",
        expect(
            perfectionist::overly_long_function,
            reason = "The conic command family stays in one exhaustive dispatch."
        )
    )]
    pub(super) fn apply_conic_loci(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddParabolaFocusDirectrix {
                label,
                focus,
                directrix,
            } => self.apply_parabola(label, focus, directrix),
            GeoCommand::AddConicCenter { label, conic } => self.apply_conic_center(label, conic),
            GeoCommand::AddPoleFromLine { label, line, conic } => {
                self.apply_pole(label, line, conic)
            }
            GeoCommand::AddPolarFromPoint {
                label,
                point,
                conic,
            } => self.apply_polar(label, point, conic),
            GeoCommand::AddPolarConic {
                label,
                reference,
                target,
                mode,
            } => self.apply_polar_conic(label, reference, target, mode),
            GeoCommand::AddTangentAtPoint {
                label,
                point,
                conic,
            } => self.apply_tangent_at_point(label, point, conic),
            GeoCommand::AddTangentPoint {
                label,
                tangent,
                conic,
            } => self.apply_tangent_point(label, tangent, conic),
            GeoCommand::AddTangentFromPoint {
                label,
                point,
                conic,
                index,
            } => self.apply_tangent_from_point(label, point, conic, index),
            GeoCommand::AddCommonTangent {
                label,
                first,
                second,
                index,
            } => self.apply_common_tangent(label, first, second, index),
            GeoCommand::AddRemainingTangentFromPoint {
                label,
                point,
                conic,
                excluded,
                index,
            } => self.apply_remaining_tangent_from_point(label, point, conic, excluded, index),
            GeoCommand::AddRemainingCommonTangent {
                label,
                first,
                second,
                excluded,
                index,
            } => self.apply_remaining_common_tangent(label, first, second, excluded, index),
            _ => unreachable!("apply_conic_loci receives only locus-defined conic commands"),
        }
    }

    fn apply_parabola(
        &mut self,
        label: Label,
        focus: Label,
        directrix: Label,
    ) -> Result<(), CommandError> {
        self.require_point(&focus)?;
        self.require_supporting_line(&directrix)?;
        self.insert(
            label,
            ObjectDefinition::ParabolaFocusDirectrix { focus, directrix },
        )
    }

    fn apply_conic_center(&mut self, label: Label, conic: Label) -> Result<(), CommandError> {
        self.require_conic(&conic)?;
        self.insert(label, ObjectDefinition::ConicCenter { conic })
    }

    fn apply_pole(&mut self, label: Label, line: Label, conic: Label) -> Result<(), CommandError> {
        self.require_supporting_line(&line)?;
        self.require_conic(&conic)?;
        self.insert(label, ObjectDefinition::PoleFromLine { line, conic })
    }

    fn apply_polar(
        &mut self,
        label: Label,
        point: Label,
        conic: Label,
    ) -> Result<(), CommandError> {
        self.require_point(&point)?;
        self.require_conic(&conic)?;
        self.insert(label, ObjectDefinition::PolarFromPoint { point, conic })
    }

    fn apply_polar_conic(
        &mut self,
        label: Label,
        reference: Label,
        target: Label,
        mode: crate::PolarConicMode,
    ) -> Result<(), CommandError> {
        self.require_conic(&reference)?;
        self.require_conic(&target)?;
        self.insert(
            label,
            ObjectDefinition::PolarConic {
                reference,
                target,
                mode,
            },
        )
    }

    fn apply_tangent_at_point(
        &mut self,
        label: Label,
        point: Label,
        conic: Label,
    ) -> Result<(), CommandError> {
        self.require_point(&point)?;
        self.require_conic(&conic)?;
        let incident = self
            .evaluate()
            .ok()
            .and_then(
                |snapshot| match (snapshot.object(&point), snapshot.object(&conic)) {
                    (
                        Some(crate::GeometricObject::Point(point)),
                        Some(crate::GeometricObject::Conic(conic)),
                    ) => Some(conic.is_incident_with(point)),
                    _ => None,
                },
            )
            .unwrap_or(false);
        if !incident {
            return Err(CommandError::PointNotOnConic { point, conic });
        }
        self.insert(label, ObjectDefinition::TangentAtPoint { point, conic })
    }

    fn apply_tangent_point(
        &mut self,
        label: Label,
        tangent: Label,
        conic: Label,
    ) -> Result<(), CommandError> {
        self.require_supporting_line(&tangent)?;
        self.require_conic(&conic)?;
        self.insert(label, ObjectDefinition::TangentPoint { tangent, conic })
    }

    fn apply_tangent_from_point(
        &mut self,
        label: Label,
        point: Label,
        conic: Label,
        index: u32,
    ) -> Result<(), CommandError> {
        self.require_point(&point)?;
        self.require_conic(&conic)?;
        Self::require_tangent_index(&label, index, 2)?;
        self.insert(
            label,
            ObjectDefinition::TangentFromPoint {
                point,
                conic,
                index,
            },
        )
    }

    fn apply_common_tangent(
        &mut self,
        label: Label,
        first: Label,
        second: Label,
        index: u32,
    ) -> Result<(), CommandError> {
        self.require_conic(&first)?;
        self.require_conic(&second)?;
        Self::require_tangent_index(&label, index, 4)?;
        self.insert(
            label,
            ObjectDefinition::CommonTangent {
                first,
                second,
                index,
            },
        )
    }

    fn apply_remaining_tangent_from_point(
        &mut self,
        label: Label,
        point: Label,
        conic: Label,
        excluded: Vec<Label>,
        index: u32,
    ) -> Result<(), CommandError> {
        self.require_point(&point)?;
        self.require_conic(&conic)?;
        self.require_supporting_lines(&excluded)?;
        Self::require_remaining_tangent_index(&label, index, 2)?;
        self.insert(
            label,
            ObjectDefinition::RemainingTangentFromPoint {
                point,
                conic,
                excluded,
                index,
            },
        )
    }

    fn apply_remaining_common_tangent(
        &mut self,
        label: Label,
        first: Label,
        second: Label,
        excluded: Vec<Label>,
        index: u32,
    ) -> Result<(), CommandError> {
        self.require_conic(&first)?;
        self.require_conic(&second)?;
        self.require_supporting_lines(&excluded)?;
        Self::require_remaining_tangent_index(&label, index, 4)?;
        self.insert(
            label,
            ObjectDefinition::RemainingCommonTangent {
                first,
                second,
                excluded,
                index,
            },
        )
    }

    fn require_remaining_tangent_index(
        label: &Label,
        index: u32,
        maximum: u32,
    ) -> Result<(), CommandError> {
        if index == 0 || index > maximum {
            return Err(CommandError::InvalidRemainingTangentIndex {
                label: label.clone(),
                index,
                maximum,
            });
        }
        Ok(())
    }

    fn require_tangent_index(label: &Label, index: u32, maximum: u32) -> Result<(), CommandError> {
        if index == 0 || index > maximum {
            return Err(CommandError::InvalidTangentIndex {
                label: label.clone(),
                index,
                maximum,
            });
        }
        Ok(())
    }

    /// Applies a command that builds a circular arc or sector.
    pub(super) fn apply_curve(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddCircularArc {
                label,
                center,
                start,
                end,
            } => {
                self.require_real_affine_points([&center, &start, &end])?;
                self.insert(label, ObjectDefinition::CircularArc { center, start, end })
            }
            GeoCommand::AddCircularSector {
                label,
                center,
                start,
                end,
            } => {
                self.require_real_affine_points([&center, &start, &end])?;
                self.insert(
                    label,
                    ObjectDefinition::CircularSector { center, start, end },
                )
            }
            GeoCommand::AddSemicircle { label, start, end } => {
                self.require_real_affine_points([&start, &end])?;
                self.insert(label, ObjectDefinition::Semicircle { start, end })
            }
            _ => unreachable!("apply_curve receives only curve commands"),
        }
    }
}
