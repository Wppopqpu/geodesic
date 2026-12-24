use crate::{CommandError, GeoCommand};

use super::super::{Construction, ConstructionState, HistoryState};

impl Construction {
    fn capture_state(&self) -> ConstructionState {
        ConstructionState {
            definitions: self.definitions.clone(),
            branches: self.branches.clone(),
        }
    }

    fn replace_state(&mut self, state: ConstructionState) -> ConstructionState {
        ConstructionState {
            definitions: std::mem::replace(&mut self.definitions, state.definitions),
            branches: std::mem::replace(&mut self.branches, state.branches),
        }
    }

    fn replace_history(&mut self, state: HistoryState) -> HistoryState {
        match state {
            HistoryState::Snapshot(state) => HistoryState::Snapshot(self.replace_state(state)),
            HistoryState::Point {
                label,
                definition,
                branches,
            } => {
                let previous = match definition {
                    Some(definition) => self.definitions.insert(label.clone(), definition),
                    None => self.definitions.remove(&label),
                };
                HistoryState::Point {
                    label,
                    definition: previous,
                    branches: std::mem::replace(&mut self.branches, branches),
                }
            }
        }
    }

    /// Applies one command after validating all referenced labels and object kinds.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError`] when a label conflicts, a referenced object is
    /// missing, or a command expects the wrong geometric-object kind.
    pub fn apply(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        let before = match &command {
            GeoCommand::AddPoint { label, .. } => HistoryState::Point {
                label: label.clone(),
                definition: None,
                branches: self.branches.clone(),
            },
            _ => HistoryState::Snapshot(self.capture_state()),
        };
        self.apply_without_history(command)?;
        self.refresh_branches();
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
        let before = self.capture_state();
        for command in commands {
            if let Err(error) = self.apply_without_history(command) {
                self.replace_state(before);
                return Err(error);
            }
            self.refresh_branches();
        }
        self.undo_stack.push(HistoryState::Snapshot(before));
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
    ) -> Result<super::super::GeometrySnapshot, crate::PreviewError> {
        self.preview_construction(command, None)?
            .evaluate()
            .map_err(Into::into)
    }

    /// Applies a preview command using branch positions from the preceding preview.
    ///
    /// The returned construction has no undo history and does not modify `self`.
    /// Successive previews must target the same edit, though its value may change.
    ///
    /// # Errors
    ///
    /// Returns an error if the command or resulting evaluation is invalid.
    pub fn preview_construction(
        &self,
        command: GeoCommand,
        previous: Option<&Self>,
    ) -> Result<Self, crate::PreviewError> {
        let origin = self.capture_state();
        if previous.is_some_and(|state| state.preview_origin.as_ref() != Some(&origin)) {
            return Err(CommandError::InvalidIntersectionState {
                reason: "preview belongs to a different construction state".into(),
            }
            .into());
        }
        if previous.is_some_and(|state| {
            state
                .preview_command
                .as_ref()
                .is_none_or(|previous| !same_preview_target(previous, &command))
        }) {
            return Err(CommandError::InvalidIntersectionState {
                reason: "preview targets a different edit".into(),
            }
            .into());
        }
        let mut preview = Self {
            definitions: self.definitions.clone(),
            builtins: self.builtins.clone(),
            branches: previous
                .map_or_else(|| self.branches.clone(), |state| state.branches.clone()),
            legacy_intersection_order: self.legacy_intersection_order,
            preview_origin: Some(origin),
            preview_command: Some(command.clone()),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };
        preview.apply_without_history(command)?;
        preview.refresh_branches();
        preview.evaluate()?;
        Ok(preview)
    }

    /// Commits a command while continuing branches from its most recent preview.
    /// The final command must target the previewed edit; its value may differ.
    ///
    /// # Errors
    ///
    /// Returns the command validation error and leaves the construction unchanged.
    pub fn apply_with_preview(
        &mut self,
        command: GeoCommand,
        preview: &Self,
    ) -> Result<(), CommandError> {
        let before = self.capture_state();
        if preview.preview_origin.as_ref() != Some(&before) {
            return Err(CommandError::InvalidIntersectionState {
                reason: "preview belongs to a different construction state".into(),
            });
        }
        if preview
            .preview_command
            .as_ref()
            .is_none_or(|previous| !same_preview_target(previous, &command))
        {
            return Err(CommandError::InvalidIntersectionState {
                reason: "preview targets a different edit".into(),
            });
        }
        self.branches = preview.branches.clone();
        if let Err(error) = self.apply_without_history(command) {
            self.replace_state(before);
            return Err(error);
        }
        self.refresh_branches();
        self.undo_stack.push(HistoryState::Snapshot(before));
        self.redo_stack.clear();
        Ok(())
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
        let current = self.replace_history(prior);
        self.redo_stack.push(current);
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
        let current = self.replace_history(next);
        self.undo_stack.push(current);
        Ok(())
    }
}

fn same_preview_target(first: &GeoCommand, second: &GeoCommand) -> bool {
    match (first, second) {
        (
            GeoCommand::MovePoint { label: first, .. },
            GeoCommand::MovePoint { label: second, .. },
        )
        | (GeoCommand::MoveLine { label: first, .. }, GeoCommand::MoveLine { label: second, .. })
        | (
            GeoCommand::MovePointOnLocus { label: first, .. },
            GeoCommand::MovePointOnLocus { label: second, .. },
        )
        | (
            GeoCommand::TranslateFilledPolygon { label: first, .. },
            GeoCommand::TranslateFilledPolygon { label: second, .. },
        ) => first == second,
        _ => first == second,
    }
}
