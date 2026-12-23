use std::collections::btree_map::Entry;

use crate::{CommandError, Label, ProjectiveLine, ProjectivePoint};

use super::{
    Construction, GeoCommand, LineAngleBisectorBranch, ObjectDefinition, TransformDefinition,
};

impl Construction {
    /// Applies one command after validating all referenced labels and object kinds.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError`] when a label conflicts, a referenced object is
    /// missing, or a command expects the wrong geometric-object kind.
    pub fn apply(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        let before = self.definitions.clone();
        self.apply_without_history(command)?;
        self.undo_stack.push(before);
        self.redo_stack.clear();
        Ok(())
    }

    /// Applies several commands as one undo unit.
    ///
    /// The batch is all-or-nothing: when a command fails, every command already
    /// applied in the batch is rolled back.
    ///
    /// # Errors
    ///
    /// Returns the [`CommandError`] of the first failing command.
    pub fn apply_batch(
        &mut self,
        commands: impl IntoIterator<Item = GeoCommand>,
    ) -> Result<(), CommandError> {
        let before = self.definitions.clone();
        for command in commands {
            if let Err(error) = self.apply_without_history(command) {
                self.definitions = before;
                return Err(error);
            }
        }
        self.undo_stack.push(before);
        self.redo_stack.clear();
        Ok(())
    }

    /// Evaluates the construction as if `command` had been applied.
    ///
    /// Both history stacks and the stored definitions are left unchanged, so
    /// this is cheap enough for per-frame drag previews.
    ///
    /// # Errors
    ///
    /// Returns [`crate::PreviewError`] when the command is invalid or the
    /// previewed construction cannot be evaluated.
    pub fn evaluate_preview(
        &self,
        command: GeoCommand,
    ) -> Result<super::GeometrySnapshot, crate::PreviewError> {
        let mut preview = Self {
            definitions: self.definitions.clone(),
            builtins: self.builtins.clone(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };
        preview.apply_without_history(command)?;
        Ok(preview.evaluate()?)
    }

    /// Restores the construction state before the most recent successful command.
    ///
    /// # Errors
    ///
    /// Returns [`crate::HistoryError::NothingToUndo`] when no command can be undone.
    pub fn undo(&mut self) -> Result<(), crate::HistoryError> {
        let prior = self
            .undo_stack
            .pop()
            .ok_or(crate::HistoryError::NothingToUndo)?;
        self.redo_stack
            .push(std::mem::replace(&mut self.definitions, prior));
        Ok(())
    }

    /// Restores the construction state most recently reverted by [`Self::undo`].
    ///
    /// # Errors
    ///
    /// Returns [`crate::HistoryError::NothingToRedo`] when no command can be redone.
    pub fn redo(&mut self) -> Result<(), crate::HistoryError> {
        let next = self
            .redo_stack
            .pop()
            .ok_or(crate::HistoryError::NothingToRedo)?;
        self.undo_stack
            .push(std::mem::replace(&mut self.definitions, next));
        Ok(())
    }

    fn apply_without_history(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddPoint { .. }
            | GeoCommand::AddLine { .. }
            | GeoCommand::AddTransformed { .. }
            | GeoCommand::Remove { .. } => self.apply_simple(command),
            GeoCommand::MovePoint { .. }
            | GeoCommand::MoveLine { .. }
            | GeoCommand::MovePointOnLocus { .. } => self.apply_move(command),
            GeoCommand::AddIntersection { .. }
            | GeoCommand::AddIntersections { .. }
            | GeoCommand::AddRemainingIntersection { .. }
            | GeoCommand::AddRemainingIntersections { .. } => self.apply_intersections(command),
            GeoCommand::AddLineThrough { .. } | GeoCommand::AddAngleBisector { .. } => {
                self.apply_straight_points(command)
            }
            GeoCommand::AddSegment { .. }
            | GeoCommand::AddRay { .. }
            | GeoCommand::AddVector { .. }
            | GeoCommand::AddMidpoint { .. }
            | GeoCommand::AddPerpendicularBisector { .. } => self.apply_real_affine_points(command),
            GeoCommand::AddParallelThrough { .. }
            | GeoCommand::AddPerpendicularThrough { .. }
            | GeoCommand::AddLineAngleBisectors { .. }
            | GeoCommand::AddPointOnLocus { .. } => self.apply_straight_loci(command),
            GeoCommand::AddCircleCenterPoint { .. }
            | GeoCommand::AddCircleCenterRadius { .. }
            | GeoCommand::AddCircleThreePoints { .. } => self.apply_circle(command),
            GeoCommand::AddConicFivePoints { .. }
            | GeoCommand::AddEllipseFociPoint { .. }
            | GeoCommand::AddHyperbolaFociPoint { .. } => self.apply_conic_points(command),
            GeoCommand::AddParabolaFocusDirectrix { .. } | GeoCommand::AddConicCenter { .. } => {
                self.apply_conic_loci(command)
            }
            GeoCommand::AddCircularArc { .. }
            | GeoCommand::AddCircularSector { .. }
            | GeoCommand::AddSemicircle { .. } => self.apply_curve(command),
            GeoCommand::AddFilledPolygon { .. }
            | GeoCommand::AddPolygonArea { .. }
            | GeoCommand::AddTranslatedPolygon { .. }
            | GeoCommand::RestoreFilledPolygon { .. }
            | GeoCommand::AddRegularPolygon { .. }
            | GeoCommand::RestoreRegularPolygon { .. }
            | GeoCommand::AddRegularPolygonVertex { .. }
            | GeoCommand::TranslateFilledPolygon { .. } => self.apply_polygon(command),
        }
    }

    /// Applies a command that only inserts or removes one definition.
    fn apply_simple(&mut self, command: GeoCommand) -> Result<(), CommandError> {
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
    fn apply_move(&mut self, command: GeoCommand) -> Result<(), CommandError> {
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

    /// Applies a command that creates intersection points.
    fn apply_intersections(&mut self, command: GeoCommand) -> Result<(), CommandError> {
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

    /// Applies a command that builds a line from points or an angle bisector.
    fn apply_straight_points(&mut self, command: GeoCommand) -> Result<(), CommandError> {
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
    fn apply_real_affine_points(&mut self, command: GeoCommand) -> Result<(), CommandError> {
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

    /// Applies a command that builds a line from other loci.
    fn apply_straight_loci(&mut self, command: GeoCommand) -> Result<(), CommandError> {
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

    /// Applies a command that builds a circle.
    fn apply_circle(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddCircleCenterPoint {
                label,
                center,
                point,
            } => {
                self.require_points([&center, &point])?;
                self.insert(label, ObjectDefinition::CircleCenterPoint { center, point })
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
    fn apply_conic_points(&mut self, command: GeoCommand) -> Result<(), CommandError> {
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
    fn apply_conic_loci(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddParabolaFocusDirectrix {
                label,
                focus,
                directrix,
            } => {
                self.require_point(&focus)?;
                self.require_supporting_line(&directrix)?;
                self.insert(
                    label,
                    ObjectDefinition::ParabolaFocusDirectrix { focus, directrix },
                )
            }
            GeoCommand::AddConicCenter { label, conic } => {
                self.require_conic(&conic)?;
                self.insert(label, ObjectDefinition::ConicCenter { conic })
            }
            _ => unreachable!("apply_conic_loci receives only locus-defined conic commands"),
        }
    }

    /// Applies a command that builds a circular arc or sector.
    fn apply_curve(&mut self, command: GeoCommand) -> Result<(), CommandError> {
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

    /// Applies a command that builds or moves a polygon.
    fn apply_polygon(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddFilledPolygon { label, vertices } => {
                self.add_filled_polygon(label, vertices, false)
            }
            GeoCommand::RestoreFilledPolygon { label, vertices } => {
                self.add_filled_polygon(label, vertices, true)
            }
            GeoCommand::AddPolygonArea { label, polygon } => {
                self.require_polygon(&polygon)?;
                self.insert(label, ObjectDefinition::PolygonArea { polygon })
            }
            GeoCommand::AddTranslatedPolygon {
                label,
                polygon,
                dx,
                dy,
            } => {
                if !dx.is_finite() || !dy.is_finite() {
                    return Err(CommandError::InvalidTranslation { label });
                }
                self.require_polygon(&polygon)?;
                self.insert(
                    label,
                    ObjectDefinition::TranslatedPolygon { polygon, dx, dy },
                )
            }
            GeoCommand::AddRegularPolygon {
                label,
                first,
                second,
                sides,
            } => self.add_regular_polygon(label, first, second, sides, false),
            GeoCommand::RestoreRegularPolygon {
                label,
                first,
                second,
                sides,
            } => self.add_regular_polygon(label, first, second, sides, true),
            GeoCommand::AddRegularPolygonVertex {
                label,
                polygon,
                index,
            } => self.add_regular_polygon_vertex(label, polygon, index),
            GeoCommand::TranslateFilledPolygon { label, dx, dy } => {
                self.translate_filled_polygon(label, dx, dy)
            }
            _ => unreachable!("apply_polygon receives only polygon commands"),
        }
    }

    /// Inserts a filled polygon, requiring affine points when it is new and
    /// plain points when it is restored.
    fn add_filled_polygon(
        &mut self,
        label: Label,
        vertices: Vec<Label>,
        restored: bool,
    ) -> Result<(), CommandError> {
        if vertices.len() < 3 {
            return Err(CommandError::TooFewPolygonVertices { label });
        }
        if restored {
            self.require_points(&vertices)?;
        } else {
            self.require_real_affine_points(&vertices)?;
        }
        self.insert(label, ObjectDefinition::FilledPolygon { vertices })
    }

    /// Inserts a regular polygon, requiring affine points when it is new and
    /// plain points when it is restored.
    fn add_regular_polygon(
        &mut self,
        label: Label,
        first: Label,
        second: Label,
        sides: u32,
        restored: bool,
    ) -> Result<(), CommandError> {
        if !(3..=10_000).contains(&sides) {
            return Err(CommandError::InvalidPolygonSides { label });
        }
        if restored {
            self.require_points([&first, &second])?;
        } else {
            self.require_real_affine_points([&first, &second])?;
        }
        self.insert(
            label,
            ObjectDefinition::RegularPolygon {
                first,
                second,
                sides,
            },
        )
    }

    fn add_regular_polygon_vertex(
        &mut self,
        label: Label,
        polygon: Label,
        index: u32,
    ) -> Result<(), CommandError> {
        self.require_regular_polygon_vertex(&polygon, index)?;
        self.insert(
            label,
            ObjectDefinition::RegularPolygonVertex { polygon, index },
        )
    }

    fn require_regular_polygon_vertex(
        &self,
        polygon: &Label,
        index: u32,
    ) -> Result<(), CommandError> {
        match self.definition(polygon) {
            Some(ObjectDefinition::RegularPolygon { sides, .. })
                if (1..=*sides).contains(&index) =>
            {
                Ok(())
            }
            Some(ObjectDefinition::RegularPolygon { .. }) => {
                Err(CommandError::InvalidPolygonVertex {
                    polygon: polygon.clone(),
                    index,
                })
            }
            Some(_) => Err(CommandError::WrongObjectKind {
                label: polygon.clone(),
                expected: "regular polygon",
            }),
            None => Err(CommandError::UnknownLabel {
                label: polygon.clone(),
            }),
        }
    }

    fn translate_filled_polygon(
        &mut self,
        label: Label,
        dx: f64,
        dy: f64,
    ) -> Result<(), CommandError> {
        let vertices: Vec<&Label> = match self.definitions.get(&label) {
            Some(ObjectDefinition::FilledPolygon { vertices }) => vertices.iter().collect(),
            Some(ObjectDefinition::RegularPolygon { first, second, .. }) => {
                vec![first, second]
            }
            _ => return Err(CommandError::PolygonNotMovable { label }),
        };
        if !dx.is_finite() || !dy.is_finite() {
            return Err(CommandError::PolygonNotMovable { label });
        }
        let mut updates = Vec::with_capacity(vertices.len());
        let mut seen = std::collections::BTreeSet::new();
        for vertex in vertices {
            if !seen.insert(vertex) {
                return Err(CommandError::PolygonNotMovable { label });
            }
            let Some(ObjectDefinition::FreePoint(point)) = self.definitions.get(vertex) else {
                return Err(CommandError::PolygonNotMovable { label });
            };
            let Ok(point) = crate::real_affine_point(*point) else {
                return Err(CommandError::PolygonNotMovable { label });
            };
            let x = point.x + dx;
            let y = point.y + dy;
            if !x.is_finite() || !y.is_finite() {
                return Err(CommandError::PolygonNotMovable { label });
            }
            updates.push((vertex.clone(), crate::ProjectivePoint::real_affine(x, y)));
        }
        for (vertex, point) in updates {
            self.definitions
                .insert(vertex, ObjectDefinition::FreePoint(point));
        }
        Ok(())
    }

    fn require_polygon(&self, polygon: &Label) -> Result<(), CommandError> {
        match self.definitions.get(polygon) {
            Some(
                ObjectDefinition::FilledPolygon { .. }
                | ObjectDefinition::RegularPolygon { .. }
                | ObjectDefinition::TranslatedPolygon { .. },
            ) => Ok(()),
            Some(_) => Err(CommandError::WrongObjectKind {
                label: polygon.clone(),
                expected: "filled polygon",
            }),
            None => Err(CommandError::UnknownLabel {
                label: polygon.clone(),
            }),
        }
    }

    fn require_transform_dependencies(
        &self,
        transform: &TransformDefinition,
    ) -> Result<(), CommandError> {
        match transform {
            TransformDefinition::ReflectLine { axis } => self.require_supporting_line(axis),
            TransformDefinition::ReflectPoint { center } => self.require_point(center),
            TransformDefinition::Translate { from, to }
            | TransformDefinition::Rotate { from, to, .. }
            | TransformDefinition::Dilate { from, to, .. } => self.require_points([from, to]),
            TransformDefinition::RotatePairs {
                first,
                first_image,
                second,
                second_image,
            } => self.require_points([first, first_image, second, second_image]),
        }
    }

    fn require_points<'a>(
        &self,
        labels: impl IntoIterator<Item = &'a Label>,
    ) -> Result<(), CommandError> {
        for label in labels {
            self.require_point(label)?;
        }
        Ok(())
    }

    fn require_real_affine_points<'a>(
        &self,
        labels: impl IntoIterator<Item = &'a Label>,
    ) -> Result<(), CommandError> {
        for label in labels {
            self.require_real_affine_point(label)?;
        }
        Ok(())
    }

    fn insert(&mut self, label: Label, definition: ObjectDefinition) -> Result<(), CommandError> {
        if self.is_builtin(&label) {
            return Err(CommandError::ReservedLabel { label });
        }
        match self.definitions.entry(label) {
            Entry::Occupied(entry) => Err(CommandError::DuplicateLabel {
                label: entry.key().clone(),
            }),
            Entry::Vacant(entry) => {
                entry.insert(definition);
                Ok(())
            }
        }
    }

    fn require_point(&self, label: &Label) -> Result<(), CommandError> {
        match self.definition(label) {
            Some(definition) if self.resolves_to_point(definition) => Ok(()),
            Some(_) => Err(CommandError::WrongObjectKind {
                label: label.clone(),
                expected: "point or directed straight object",
            }),
            None => Err(CommandError::UnknownLabel {
                label: label.clone(),
            }),
        }
    }

    fn require_supporting_line(&self, label: &Label) -> Result<(), CommandError> {
        match self.definition(label) {
            Some(definition) if self.resolves_to_supporting_line(definition) => Ok(()),
            Some(_) => Err(CommandError::WrongObjectKind {
                label: label.clone(),
                expected: "line, segment, or ray",
            }),
            None => Err(CommandError::UnknownLabel {
                label: label.clone(),
            }),
        }
    }

    /// Whether a definition denotes a point, following transform sources.
    fn resolves_to_point(&self, definition: &ObjectDefinition) -> bool {
        is_point_definition(definition)
            || is_directional_definition(definition)
            || match definition {
                ObjectDefinition::Transformed { object, .. } => self
                    .definition(object)
                    .is_some_and(|source| self.resolves_to_point(source)),
                _ => false,
            }
    }

    /// Whether a definition denotes a line, segment, or ray, following
    /// transform sources.
    fn resolves_to_supporting_line(&self, definition: &ObjectDefinition) -> bool {
        is_supporting_line(definition)
            || match definition {
                ObjectDefinition::Transformed { object, .. } => self
                    .definition(object)
                    .is_some_and(|source| self.resolves_to_supporting_line(source)),
                _ => false,
            }
    }

    /// Whether a definition denotes a conic, following transform sources.
    fn resolves_to_conic(&self, definition: &ObjectDefinition) -> bool {
        is_conic(definition)
            || match definition {
                ObjectDefinition::Transformed { object, .. } => self
                    .definition(object)
                    .is_some_and(|source| self.resolves_to_conic(source)),
                _ => false,
            }
    }

    /// Returns how many canonical intersection branches a pair of objects has.
    ///
    /// The limit is the geometric maximum for the pair kind. Branches outside
    /// a bounded locus are included: they are ordered last and evaluate as
    /// undefined.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError`] when either label is not an intersectable locus.
    pub fn intersection_branch_limit(
        &self,
        first: &Label,
        second: &Label,
    ) -> Result<u32, CommandError> {
        let first = self.intersectable_kind(first)?;
        let second = self.intersectable_kind(second)?;
        Ok(match (first, second) {
            (IntersectableKind::Straight, IntersectableKind::Straight) => 1,
            (IntersectableKind::Straight, IntersectableKind::Conic)
            | (IntersectableKind::Conic, IntersectableKind::Straight) => 2,
            (IntersectableKind::Conic, IntersectableKind::Conic) => 4,
        })
    }

    fn intersectable_kind(&self, label: &Label) -> Result<IntersectableKind, CommandError> {
        match self.definition(label) {
            Some(definition) if self.resolves_to_supporting_line(definition) => {
                Ok(IntersectableKind::Straight)
            }
            Some(definition) if self.resolves_to_conic(definition) => Ok(IntersectableKind::Conic),
            Some(_) => Err(CommandError::WrongObjectKind {
                label: label.clone(),
                expected: "line, segment, ray, or circle",
            }),
            None => Err(CommandError::UnknownLabel {
                label: label.clone(),
            }),
        }
    }

    fn require_locus(&self, label: &Label) -> Result<(), CommandError> {
        match self.definition(label) {
            Some(definition)
                if self.resolves_to_supporting_line(definition)
                    || self.resolves_to_conic(definition) =>
            {
                Ok(())
            }
            Some(_) => Err(CommandError::WrongObjectKind {
                label: label.clone(),
                expected: "line, segment, ray, or circle",
            }),
            None => Err(CommandError::UnknownLabel {
                label: label.clone(),
            }),
        }
    }

    fn require_conic(&self, label: &Label) -> Result<(), CommandError> {
        match self.definition(label) {
            Some(definition) if self.resolves_to_conic(definition) => Ok(()),
            Some(_) => Err(CommandError::WrongObjectKind {
                label: label.clone(),
                expected: "conic",
            }),
            None => Err(CommandError::UnknownLabel {
                label: label.clone(),
            }),
        }
    }

    fn require_real_affine_point(&self, label: &Label) -> Result<(), CommandError> {
        self.require_point(label)?;
        let point = self
            .evaluate()
            .ok()
            .and_then(|snapshot| snapshot.object(label))
            .and_then(|object| match object {
                super::GeometricObject::Point(point) => Some(point),
                super::GeometricObject::Line(_)
                | super::GeometricObject::Segment(_)
                | super::GeometricObject::Ray(_)
                | super::GeometricObject::Vector(_)
                | super::GeometricObject::Conic(_)
                | super::GeometricObject::CircularArc(_)
                | super::GeometricObject::CircularSector(_)
                | super::GeometricObject::FilledPolygon(_)
                | super::GeometricObject::Measurement(_) => None,
            });
        match point.map(crate::real_affine_point).and_then(Result::ok) {
            Some(_) => Ok(()),
            None => Err(CommandError::NotRealAffinePoint {
                label: label.clone(),
            }),
        }
    }

    fn remove_with_dependents(&mut self, label: &Label) -> Result<(), CommandError> {
        if self.is_builtin(label) {
            return Err(CommandError::ReservedLabel {
                label: label.clone(),
            });
        }
        if !self.definitions.contains_key(label) {
            return Err(CommandError::UnknownLabel {
                label: label.clone(),
            });
        }
        let mut removed = std::collections::BTreeSet::from([label.clone()]);
        loop {
            let mut changed = false;
            for (candidate, definition) in &self.definitions {
                if removed.contains(candidate) {
                    continue;
                }
                let grouped_with_removed = matches!(definition, ObjectDefinition::LineAngleBisector { group, .. } if removed.iter().any(|removed_label| matches!(self.definitions.get(removed_label), Some(ObjectDefinition::LineAngleBisector { group: removed_group, .. }) if group == removed_group)));
                if grouped_with_removed
                    || definition_dependencies(definition)
                        .iter()
                        .any(|dependency| removed.contains(*dependency))
                {
                    removed.insert(candidate.clone());
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        self.definitions
            .retain(|candidate, _| !removed.contains(candidate));
        Ok(())
    }
}

fn definition_dependencies(definition: &ObjectDefinition) -> Vec<&Label> {
    match definition {
        ObjectDefinition::FreePoint(_) | ObjectDefinition::FreeLine(_) => Vec::new(),
        ObjectDefinition::FilledPolygon { .. }
        | ObjectDefinition::PolygonArea { .. }
        | ObjectDefinition::TranslatedPolygon { .. }
        | ObjectDefinition::RegularPolygon { .. }
        | ObjectDefinition::RegularPolygonVertex { .. } => polygon_dependencies(definition),
        ObjectDefinition::LineThrough { .. }
        | ObjectDefinition::Intersection { .. }
        | ObjectDefinition::Segment { .. }
        | ObjectDefinition::Vector { .. }
        | ObjectDefinition::Midpoint { .. }
        | ObjectDefinition::PerpendicularBisector { .. }
        | ObjectDefinition::AngleBisector { .. }
        | ObjectDefinition::LineAngleBisector { .. }
        | ObjectDefinition::ParallelThrough { .. }
        | ObjectDefinition::PerpendicularThrough { .. }
        | ObjectDefinition::Ray { .. }
        | ObjectDefinition::PointOnLocus { .. } => straight_dependencies(definition),
        ObjectDefinition::CircleCenterPoint { .. }
        | ObjectDefinition::CircleCenterRadius { .. }
        | ObjectDefinition::CircleThreePoints { .. }
        | ObjectDefinition::ConicFivePoints { .. }
        | ObjectDefinition::EllipseFociPoint { .. }
        | ObjectDefinition::HyperbolaFociPoint { .. }
        | ObjectDefinition::ParabolaFocusDirectrix { .. }
        | ObjectDefinition::ConicCenter { .. } => conic_dependencies(definition),
        ObjectDefinition::CircularArc { .. }
        | ObjectDefinition::CircularSector { .. }
        | ObjectDefinition::Semicircle { .. } => curve_dependencies(definition),
        ObjectDefinition::RemainingIntersection { .. } | ObjectDefinition::Transformed { .. } => {
            compound_dependencies(definition)
        }
    }
}

fn polygon_dependencies(definition: &ObjectDefinition) -> Vec<&Label> {
    match definition {
        ObjectDefinition::FilledPolygon { vertices } => vertices.iter().collect(),
        ObjectDefinition::PolygonArea { polygon }
        | ObjectDefinition::TranslatedPolygon { polygon, .. }
        | ObjectDefinition::RegularPolygonVertex { polygon, .. } => vec![polygon],
        ObjectDefinition::RegularPolygon { first, second, .. } => vec![first, second],
        _ => unreachable!("definition_dependencies routes only polygons here"),
    }
}

fn straight_dependencies(definition: &ObjectDefinition) -> Vec<&Label> {
    match definition {
        ObjectDefinition::LineThrough { first, second }
        | ObjectDefinition::Intersection { first, second, .. }
        | ObjectDefinition::Segment {
            start: first,
            end: second,
        }
        | ObjectDefinition::Vector {
            start: first,
            end: second,
        }
        | ObjectDefinition::Midpoint { first, second }
        | ObjectDefinition::PerpendicularBisector { first, second }
        | ObjectDefinition::LineAngleBisector { first, second, .. } => vec![first, second],
        ObjectDefinition::ParallelThrough { point, line }
        | ObjectDefinition::PerpendicularThrough { point, line } => vec![point, line],
        ObjectDefinition::Ray { origin, through } => vec![origin, through],
        ObjectDefinition::PointOnLocus { locus, .. } => vec![locus],
        ObjectDefinition::AngleBisector {
            first,
            vertex,
            second,
        } => vec![first, vertex, second],
        _ => unreachable!("definition_dependencies routes only straight objects here"),
    }
}

fn conic_dependencies(definition: &ObjectDefinition) -> Vec<&Label> {
    match definition {
        ObjectDefinition::CircleCenterPoint { center, point } => vec![center, point],
        ObjectDefinition::CircleCenterRadius { center, .. } => vec![center],
        ObjectDefinition::CircleThreePoints {
            first,
            second,
            third,
        } => vec![first, second, third],
        ObjectDefinition::ConicFivePoints {
            first,
            second,
            third,
            fourth,
            fifth,
        } => vec![first, second, third, fourth, fifth],
        ObjectDefinition::EllipseFociPoint {
            first_focus,
            second_focus,
            point,
        }
        | ObjectDefinition::HyperbolaFociPoint {
            first_focus,
            second_focus,
            point,
        } => vec![first_focus, second_focus, point],
        ObjectDefinition::ParabolaFocusDirectrix { focus, directrix } => vec![focus, directrix],
        ObjectDefinition::ConicCenter { conic } => vec![conic],
        _ => unreachable!("definition_dependencies routes only conics here"),
    }
}

fn curve_dependencies(definition: &ObjectDefinition) -> Vec<&Label> {
    match definition {
        ObjectDefinition::CircularArc { center, start, end }
        | ObjectDefinition::CircularSector { center, start, end } => {
            vec![center, start, end]
        }
        ObjectDefinition::Semicircle { start, end } => vec![start, end],
        _ => unreachable!("definition_dependencies routes only curves here"),
    }
}

fn compound_dependencies(definition: &ObjectDefinition) -> Vec<&Label> {
    match definition {
        ObjectDefinition::RemainingIntersection {
            first,
            second,
            excluded,
            ..
        } => {
            let mut dependencies = vec![first, second];
            dependencies.extend(excluded);
            dependencies
        }
        ObjectDefinition::Transformed { object, transform } => {
            let mut dependencies = vec![object];
            dependencies.extend(transform.dependencies());
            dependencies
        }
        _ => unreachable!("definition_dependencies routes only compound objects here"),
    }
}

/// Geometric kind of an object accepted by intersection commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IntersectableKind {
    /// A line, segment, or ray.
    Straight,
    /// A conic.
    Conic,
}

fn is_supporting_line(definition: &ObjectDefinition) -> bool {
    matches!(
        definition,
        ObjectDefinition::FreeLine(_)
            | ObjectDefinition::LineThrough { .. }
            | ObjectDefinition::ParallelThrough { .. }
            | ObjectDefinition::PerpendicularThrough { .. }
            | ObjectDefinition::PerpendicularBisector { .. }
            | ObjectDefinition::AngleBisector { .. }
            | ObjectDefinition::LineAngleBisector { .. }
            | ObjectDefinition::Segment { .. }
            | ObjectDefinition::Ray { .. },
    )
}

fn is_conic(definition: &ObjectDefinition) -> bool {
    matches!(
        definition,
        ObjectDefinition::CircleCenterPoint { .. }
            | ObjectDefinition::CircleCenterRadius { .. }
            | ObjectDefinition::CircleThreePoints { .. }
            | ObjectDefinition::ConicFivePoints { .. }
            | ObjectDefinition::EllipseFociPoint { .. }
            | ObjectDefinition::HyperbolaFociPoint { .. }
            | ObjectDefinition::ParabolaFocusDirectrix { .. },
    )
}

/// Whether a definition always evaluates to a point.
fn is_point_definition(definition: &ObjectDefinition) -> bool {
    matches!(
        definition,
        ObjectDefinition::FreePoint(_)
            | ObjectDefinition::Intersection { .. }
            | ObjectDefinition::RemainingIntersection { .. }
            | ObjectDefinition::Midpoint { .. }
            | ObjectDefinition::PointOnLocus { .. }
            | ObjectDefinition::ConicCenter { .. }
            | ObjectDefinition::RegularPolygonVertex { .. },
    )
}

/// Whether a definition evaluates to an object with a straight direction that
/// can stand for its point at infinity.
fn is_directional_definition(definition: &ObjectDefinition) -> bool {
    is_supporting_line(definition) || matches!(definition, ObjectDefinition::Vector { .. })
}
