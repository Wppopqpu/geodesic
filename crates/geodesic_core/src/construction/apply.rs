use std::collections::btree_map::Entry;

use crate::{CommandError, Label};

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

    #[allow(
        clippy::too_many_lines,
        reason = "All command variants share one atomic history boundary."
    )]
    fn apply_without_history(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddPoint { label, point } => {
                self.insert(label, ObjectDefinition::FreePoint(point))
            }
            GeoCommand::MovePoint { label, point } => {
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
            GeoCommand::MoveLine { label, line } => {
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
            GeoCommand::AddLine { label, line } => {
                self.insert(label, ObjectDefinition::FreeLine(line))
            }
            GeoCommand::AddLineThrough {
                label,
                first,
                second,
            } => {
                self.require_point(&first)?;
                self.require_point(&second)?;
                self.insert(label, ObjectDefinition::LineThrough { first, second })
            }
            GeoCommand::AddIntersection {
                label,
                first,
                second,
                branch,
            } => {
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
            GeoCommand::AddIntersections {
                labels,
                first,
                second,
            } => {
                let maximum = self.intersection_branch_limit(&first, &second)?;
                let count = u32::try_from(labels.len()).unwrap_or(u32::MAX);
                if labels.is_empty() || count > maximum {
                    return Err(CommandError::InvalidIntersectionLabels {
                        count: labels.len(),
                        expected: maximum,
                    });
                }
                let mut unique = std::collections::BTreeSet::new();
                for label in &labels {
                    if !unique.insert(label.clone()) || self.contains_label(label) {
                        return Err(CommandError::DuplicateLabel {
                            label: label.clone(),
                        });
                    }
                }
                for (index, label) in labels.into_iter().enumerate() {
                    let branch = u32::try_from(index + 1).unwrap_or(u32::MAX);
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
            GeoCommand::AddRemainingIntersection {
                label,
                first,
                second,
                excluded,
                index,
            } => {
                let maximum = self.intersection_branch_limit(&first, &second)?;
                if index == 0 || index > maximum {
                    return Err(CommandError::InvalidRemainingIndex {
                        label,
                        index,
                        maximum,
                    });
                }
                for dependency in &excluded {
                    self.require_point(dependency)?;
                }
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
            GeoCommand::AddRemainingIntersections {
                labels,
                first,
                second,
                excluded,
            } => {
                let maximum = self.intersection_branch_limit(&first, &second)?;
                let count = u32::try_from(labels.len()).unwrap_or(u32::MAX);
                if labels.is_empty() || count > maximum {
                    return Err(CommandError::InvalidIntersectionLabels {
                        count: labels.len(),
                        expected: maximum,
                    });
                }
                for dependency in &excluded {
                    self.require_point(dependency)?;
                }
                let mut unique = std::collections::BTreeSet::new();
                for label in &labels {
                    if !unique.insert(label.clone()) || self.contains_label(label) {
                        return Err(CommandError::DuplicateLabel {
                            label: label.clone(),
                        });
                    }
                }
                for (offset, label) in labels.into_iter().enumerate() {
                    let index = u32::try_from(offset + 1).unwrap_or(u32::MAX);
                    self.definitions.insert(
                        label,
                        ObjectDefinition::RemainingIntersection {
                            first: first.clone(),
                            second: second.clone(),
                            excluded: excluded.clone(),
                            index,
                        },
                    );
                }
                Ok(())
            }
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
            GeoCommand::AddSegment { label, start, end } => {
                self.require_real_affine_point(&start)?;
                self.require_real_affine_point(&end)?;
                self.insert(label, ObjectDefinition::Segment { start, end })
            }
            GeoCommand::AddRay {
                label,
                origin,
                through,
            } => {
                self.require_real_affine_point(&origin)?;
                self.require_real_affine_point(&through)?;
                self.insert(label, ObjectDefinition::Ray { origin, through })
            }
            GeoCommand::AddVector { label, start, end } => {
                self.require_real_affine_point(&start)?;
                self.require_real_affine_point(&end)?;
                self.insert(label, ObjectDefinition::Vector { start, end })
            }
            GeoCommand::AddCircleCenterPoint {
                label,
                center,
                point,
            } => {
                self.require_point(&center)?;
                self.require_point(&point)?;
                self.insert(label, ObjectDefinition::CircleCenterPoint { center, point })
            }
            GeoCommand::AddCircleCenterRadius {
                label,
                center,
                radius,
            } => {
                self.require_point(&center)?;
                if !radius.is_finite() || radius <= crate::STANDARD_PRECISION {
                    return Err(crate::CommandError::InvalidRadius { label });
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
                self.require_point(&first)?;
                self.require_point(&second)?;
                self.require_point(&third)?;
                self.insert(
                    label,
                    ObjectDefinition::CircleThreePoints {
                        first,
                        second,
                        third,
                    },
                )
            }
            GeoCommand::AddConicFivePoints {
                label,
                first,
                second,
                third,
                fourth,
                fifth,
            } => {
                for dependency in [&first, &second, &third, &fourth, &fifth] {
                    self.require_point(dependency)?;
                }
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
            } => {
                self.require_point(&first_focus)?;
                self.require_point(&second_focus)?;
                self.require_point(&point)?;
                self.insert(
                    label,
                    ObjectDefinition::EllipseFociPoint {
                        first_focus,
                        second_focus,
                        point,
                    },
                )
            }
            GeoCommand::AddHyperbolaFociPoint {
                label,
                first_focus,
                second_focus,
                point,
            } => {
                self.require_point(&first_focus)?;
                self.require_point(&second_focus)?;
                self.require_point(&point)?;
                self.insert(
                    label,
                    ObjectDefinition::HyperbolaFociPoint {
                        first_focus,
                        second_focus,
                        point,
                    },
                )
            }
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
            GeoCommand::AddCircularArc {
                label,
                center,
                start,
                end,
            } => {
                self.require_real_affine_point(&center)?;
                self.require_real_affine_point(&start)?;
                self.require_real_affine_point(&end)?;
                self.insert(label, ObjectDefinition::CircularArc { center, start, end })
            }
            GeoCommand::AddCircularSector {
                label,
                center,
                start,
                end,
            } => {
                self.require_real_affine_point(&center)?;
                self.require_real_affine_point(&start)?;
                self.require_real_affine_point(&end)?;
                self.insert(
                    label,
                    ObjectDefinition::CircularSector { center, start, end },
                )
            }
            GeoCommand::AddSemicircle { label, start, end } => {
                self.require_real_affine_point(&start)?;
                self.require_real_affine_point(&end)?;
                self.insert(label, ObjectDefinition::Semicircle { start, end })
            }
            GeoCommand::AddFilledPolygon { label, vertices } => {
                if vertices.len() < 3 {
                    return Err(CommandError::TooFewPolygonVertices { label });
                }
                for vertex in &vertices {
                    self.require_real_affine_point(vertex)?;
                }
                self.insert(label, ObjectDefinition::FilledPolygon { vertices })
            }
            GeoCommand::AddPolygonArea { label, polygon } => {
                match self.definitions.get(&polygon) {
                    Some(
                        ObjectDefinition::FilledPolygon { .. }
                        | ObjectDefinition::RegularPolygon { .. }
                        | ObjectDefinition::TranslatedPolygon { .. },
                    ) => {}
                    Some(_) => {
                        return Err(CommandError::WrongObjectKind {
                            label: polygon,
                            expected: "filled polygon",
                        });
                    }
                    None => return Err(CommandError::UnknownLabel { label: polygon }),
                }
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
                match self.definitions.get(&polygon) {
                    Some(
                        ObjectDefinition::FilledPolygon { .. }
                        | ObjectDefinition::RegularPolygon { .. }
                        | ObjectDefinition::TranslatedPolygon { .. },
                    ) => {}
                    Some(_) => {
                        return Err(CommandError::WrongObjectKind {
                            label: polygon,
                            expected: "filled polygon",
                        });
                    }
                    None => return Err(CommandError::UnknownLabel { label: polygon }),
                }
                self.insert(
                    label,
                    ObjectDefinition::TranslatedPolygon { polygon, dx, dy },
                )
            }
            GeoCommand::RestoreFilledPolygon { label, vertices } => {
                if vertices.len() < 3 {
                    return Err(CommandError::TooFewPolygonVertices { label });
                }
                for vertex in &vertices {
                    self.require_point(vertex)?;
                }
                self.insert(label, ObjectDefinition::FilledPolygon { vertices })
            }
            GeoCommand::AddRegularPolygon {
                label,
                first,
                second,
                sides,
            } => {
                if !(3..=10_000).contains(&sides) {
                    return Err(CommandError::InvalidPolygonSides { label });
                }
                self.require_real_affine_point(&first)?;
                self.require_real_affine_point(&second)?;
                self.insert(
                    label,
                    ObjectDefinition::RegularPolygon {
                        first,
                        second,
                        sides,
                    },
                )
            }
            GeoCommand::RestoreRegularPolygon {
                label,
                first,
                second,
                sides,
            } => {
                if !(3..=10_000).contains(&sides) {
                    return Err(CommandError::InvalidPolygonSides { label });
                }
                self.require_point(&first)?;
                self.require_point(&second)?;
                self.insert(
                    label,
                    ObjectDefinition::RegularPolygon {
                        first,
                        second,
                        sides,
                    },
                )
            }
            GeoCommand::AddRegularPolygonVertex {
                label,
                polygon,
                index,
            } => {
                match self.definition(&polygon) {
                    Some(ObjectDefinition::RegularPolygon { sides, .. })
                        if (1..=*sides).contains(&index) => {}
                    Some(ObjectDefinition::RegularPolygon { .. }) => {
                        return Err(CommandError::InvalidPolygonVertex { polygon, index });
                    }
                    Some(_) => {
                        return Err(CommandError::WrongObjectKind {
                            label: polygon,
                            expected: "regular polygon",
                        });
                    }
                    None => return Err(CommandError::UnknownLabel { label: polygon }),
                }
                self.insert(
                    label,
                    ObjectDefinition::RegularPolygonVertex { polygon, index },
                )
            }
            GeoCommand::AddTransformed {
                label,
                object,
                transform,
            } => {
                if self.definition(&object).is_none() {
                    return Err(CommandError::UnknownLabel { label: object });
                }
                let image = transform.clone();
                match transform {
                    TransformDefinition::ReflectLine { axis } => {
                        self.require_supporting_line(&axis)?;
                    }
                    TransformDefinition::ReflectPoint { center } => {
                        self.require_point(&center)?;
                    }
                    TransformDefinition::Translate { from, to }
                    | TransformDefinition::Rotate { from, to, .. }
                    | TransformDefinition::Dilate { from, to, .. } => {
                        self.require_point(&from)?;
                        self.require_point(&to)?;
                    }
                    TransformDefinition::RotatePairs {
                        first,
                        first_image,
                        second,
                        second_image,
                    } => {
                        for point in [first, first_image, second, second_image] {
                            self.require_point(&point)?;
                        }
                    }
                }
                self.insert(
                    label,
                    ObjectDefinition::Transformed {
                        object,
                        transform: image,
                    },
                )
            }
            GeoCommand::TranslateFilledPolygon { label, dx, dy } => {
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
                    let Some(ObjectDefinition::FreePoint(point)) = self.definitions.get(vertex)
                    else {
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
            GeoCommand::AddMidpoint {
                label,
                first,
                second,
            } => {
                self.require_real_affine_point(&first)?;
                self.require_real_affine_point(&second)?;
                self.insert(label, ObjectDefinition::Midpoint { first, second })
            }
            GeoCommand::AddPerpendicularBisector {
                label,
                first,
                second,
            } => {
                self.require_real_affine_point(&first)?;
                self.require_real_affine_point(&second)?;
                self.insert(
                    label,
                    ObjectDefinition::PerpendicularBisector { first, second },
                )
            }
            GeoCommand::AddAngleBisector {
                label,
                first,
                vertex,
                second,
            } => {
                self.require_real_affine_point(&first)?;
                self.require_real_affine_point(&vertex)?;
                self.require_real_affine_point(&second)?;
                self.insert(
                    label,
                    ObjectDefinition::AngleBisector {
                        first,
                        vertex,
                        second,
                    },
                )
            }
            GeoCommand::AddLineAngleBisectors {
                first_label,
                second_label,
                first,
                second,
            } => {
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
            GeoCommand::Remove { label } => self.remove_with_dependents(&label),
        }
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
        match point.and_then(|point| crate::real_affine_point(point).ok()) {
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
        ObjectDefinition::FilledPolygon { vertices } => vertices.iter().collect(),
        ObjectDefinition::PolygonArea { polygon }
        | ObjectDefinition::TranslatedPolygon { polygon, .. }
        | ObjectDefinition::RegularPolygonVertex { polygon, .. } => vec![polygon],
        ObjectDefinition::RegularPolygon { first, second, .. }
        | ObjectDefinition::LineThrough { first, second }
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
        ObjectDefinition::PointOnLocus { locus, .. } => vec![locus],
        ObjectDefinition::Ray { origin, through } => vec![origin, through],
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
        ObjectDefinition::CircularArc { center, start, end }
        | ObjectDefinition::CircularSector { center, start, end } => {
            vec![center, start, end]
        }
        ObjectDefinition::Semicircle { start, end } => vec![start, end],
        ObjectDefinition::AngleBisector {
            first,
            vertex,
            second,
        } => vec![first, vertex, second],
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
            | ObjectDefinition::Ray { .. }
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
            | ObjectDefinition::ParabolaFocusDirectrix { .. }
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
            | ObjectDefinition::RegularPolygonVertex { .. }
    )
}

/// Whether a definition evaluates to an object with a straight direction that
/// can stand for its point at infinity.
fn is_directional_definition(definition: &ObjectDefinition) -> bool {
    is_supporting_line(definition) || matches!(definition, ObjectDefinition::Vector { .. })
}
