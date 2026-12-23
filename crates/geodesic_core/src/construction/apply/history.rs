use crate::{CommandError, GeoCommand};

use super::super::Construction;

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
    ) -> Result<super::super::GeometrySnapshot, crate::PreviewError> {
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
}
