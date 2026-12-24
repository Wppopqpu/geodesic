//! Coalesced automatic saves and recovery copies for interrupted sessions.
//!
//! The Android activity reports pause, stop, and back requests through
//! [`crate::lifecycle`]. This module turns repeated requests into at most one
//! pending save. A project with a document saves to it asynchronously; an
//! untitled project, or a save that did not persist the latest edits, writes a
//! recovery copy instead. The copy lives in the platform's cache directory and
//! is read back on the next start by [`load_recovery`].

use crate::geodesic_document::Project;
use bevy::prelude::{Res, ResMut, Resource};

use crate::document;
use crate::file_service::FileService;
use crate::state::{GuiState, UiPlatform};

/// One action the automatic-save driver should take this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AutosaveStep {
    /// Nothing to do.
    Idle,
    /// Write a recovery copy for the current revision.
    WriteRecovery,
    /// Save the current project to its document.
    SaveDocument,
}

/// Coalescing state of automatic saves.
#[derive(Resource, Default)]
pub(crate) struct AutosaveState {
    /// A lifecycle or back request asked to protect the document.
    protect: bool,
    /// The document save should not be retried; keep the recovery copy.
    prefer_recovery: bool,
    /// Revision of the last recovery copy written by this session.
    recovered_revision: Option<u64>,
    /// A document save started by the driver is waiting for its outcome.
    document_in_flight: bool,
    /// Latest revision observed, recorded when a recovery copy is written.
    revision: u64,
}

impl AutosaveState {
    /// Records a pause, stop, or back request; repeated requests coalesce.
    pub(crate) fn trigger(&mut self) {
        self.protect = true;
        self.prefer_recovery = false;
    }

    /// Advances the state machine for the current document.
    ///
    /// Returns the one action to take now. The caller reports a written
    /// recovery copy with [`Self::recovery_written`] and a started save with
    /// [`Self::document_started`].
    pub(crate) fn observe(
        &mut self,
        revision: u64,
        dirty: bool,
        busy: bool,
        has_document: bool,
    ) -> AutosaveStep {
        self.revision = revision;
        if self.document_in_flight && !busy {
            self.document_in_flight = false;
            if dirty {
                // The save failed or missed newer edits: keep a recovery copy
                // instead of retrying the document on every frame.
                self.protect = true;
                self.prefer_recovery = true;
            }
        }
        if !dirty {
            self.protect = false;
            self.prefer_recovery = false;
            return AutosaveStep::Idle;
        }
        if !self.protect {
            return AutosaveStep::Idle;
        }
        // A document is the primary destination; a recovery copy covers an
        // untitled project or a save that could not persist the latest edits.
        if (!has_document || self.prefer_recovery) && self.recovered_revision != Some(revision) {
            return AutosaveStep::WriteRecovery;
        }
        if has_document && !self.prefer_recovery && !busy && !self.document_in_flight {
            return AutosaveStep::SaveDocument;
        }
        if !has_document || self.prefer_recovery {
            self.protect = false;
        }
        AutosaveStep::Idle
    }

    /// Marks the current revision as safely written to the recovery copy.
    pub(crate) fn recovery_written(&mut self) {
        self.recovered_revision = Some(self.revision);
    }

    /// Marks a document save as started; its outcome is observed later.
    pub(crate) fn document_started(&mut self) {
        self.document_in_flight = true;
        self.protect = false;
    }

    /// Stops protecting after a recovery copy could not be written.
    pub(crate) fn abandon(&mut self) {
        self.protect = false;
        self.prefer_recovery = false;
    }

    /// Whether this session wrote a recovery copy which a clean document makes
    /// obsolete.
    pub(crate) const fn has_recovery(&self) -> bool {
        self.recovered_revision.is_some()
    }

    /// Forgets the recovery copy after it was discarded.
    pub(crate) fn recovery_discarded(&mut self) {
        self.recovered_revision = None;
    }
}

/// A recovery copy offered to the user at startup.
#[derive(Resource, Default)]
pub(crate) struct RecoveryPrompt {
    project: Option<Project>,
}

impl RecoveryPrompt {
    /// Whether the prompt is showing.
    pub(crate) const fn is_open(&self) -> bool {
        self.project.is_some()
    }

    /// The recovered project, while the prompt is showing.
    pub(crate) fn project(&self) -> Option<&Project> {
        self.project.as_ref()
    }

    /// Offers a parsed recovery copy.
    fn offer(&mut self, project: Project) {
        self.project = Some(project);
    }

    /// Hides the prompt, keeping the recovery copy on disk.
    pub(crate) fn dismiss(&mut self) {
        self.project = None;
    }

    fn take(&mut self) -> Option<Project> {
        self.project.take()
    }
}

/// The user's answer to a recovery prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecoveryChoice {
    /// Load the recovered project.
    Restore,
    /// Delete the recovery copy and keep the current project.
    Discard,
}

/// Applies a recovery choice and removes the offered copy.
pub(crate) fn apply_recovery_choice(
    choice: RecoveryChoice,
    prompt: &mut RecoveryPrompt,
    state: &mut GuiState,
    files: &FileService,
) {
    match choice {
        RecoveryChoice::Restore => {
            if let Some(project) = prompt.take() {
                state.replace_project(project);
                "restored unsaved work".clone_into(&mut state.message);
            }
        }
        RecoveryChoice::Discard => {
            prompt.dismiss();
            "discarded the recovery copy".clone_into(&mut state.message);
        }
    }
    files.discard_recovery();
}

/// Reads a recovery copy left by an interrupted session into the prompt.
#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy systems receive resource wrappers by value."
)]
pub(crate) fn load_recovery(
    files: Res<FileService>,
    mut prompt: ResMut<RecoveryPrompt>,
    mut state: ResMut<GuiState>,
) {
    let Some(bytes) = files.read_recovery() else {
        return;
    };
    match document::load_project("recovery.geodesic.lisp", &bytes) {
        Ok((project, _)) => prompt.offer(project),
        Err(error) => {
            files.discard_recovery();
            state.message = format!("discarded an unreadable recovery copy: {error}");
        }
    }
}

/// Drives coalesced automatic saves from lifecycle and back requests.
#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy systems receive resource wrappers by value."
)]
pub(crate) fn drive_autosave(
    mut state: ResMut<GuiState>,
    mut files: ResMut<FileService>,
    mut autosave: ResMut<AutosaveState>,
    platform: Res<UiPlatform>,
) {
    if !platform.touch {
        return;
    }
    let step = autosave.observe(
        state.edit_revision,
        state.is_dirty(),
        files.is_busy(),
        has_current_document(&state),
    );
    match step {
        AutosaveStep::WriteRecovery => {
            let contents = match document::save_project(&state.project) {
                Ok(contents) => contents,
                Err(error) => {
                    state.message = format!("error: {error}");
                    autosave.abandon();
                    return;
                }
            };
            match files.write_recovery(&contents) {
                Ok(()) => autosave.recovery_written(),
                Err(message) => {
                    state.message = format!("error: {message}");
                    autosave.abandon();
                }
            }
        }
        AutosaveStep::SaveDocument => {
            let contents = match document::save_project(&state.project) {
                Ok(contents) => contents,
                Err(error) => {
                    state.message = format!("error: {error}");
                    autosave.abandon();
                    return;
                }
            };
            let suggested_name = document::project_file_name(state.document_name.as_deref());
            state.begin_save();
            if files.request_save_existing(state.workspace.active_id(), suggested_name, contents) {
                autosave.document_started();
            } else {
                state.abandon_save();
            }
        }
        AutosaveStep::Idle => {}
    }
    if !state.is_dirty() && autosave.has_recovery() {
        files.discard_recovery();
        autosave.recovery_discarded();
    }
}

/// Whether the project has a writable document behind it.
fn has_current_document(state: &GuiState) -> bool {
    state
        .document_name
        .as_deref()
        .is_some_and(document::is_project_name)
}

#[cfg(test)]
mod tests {
    use super::{
        AutosaveState, AutosaveStep, RecoveryChoice, RecoveryPrompt, apply_recovery_choice,
    };
    use crate::file_service::{FileBackend, FileOutcome, FileRequest, FileService};
    use crate::geodesic_document::Project;
    use crate::state::GuiState;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    /// Backend which keeps queued requests and an in-memory recovery copy.
    #[derive(Default, Clone)]
    struct FakeBackend {
        requests: Arc<Mutex<Vec<FileRequest>>>,
        outcomes: Arc<Mutex<VecDeque<FileOutcome>>>,
        recovery: Arc<Mutex<Option<Vec<u8>>>>,
    }

    impl FileBackend for FakeBackend {
        fn start(&self, request: FileRequest) {
            self.requests.lock().expect("requests").push(request);
        }

        fn poll(&self) -> Option<FileOutcome> {
            self.outcomes.lock().expect("outcomes").pop_front()
        }

        fn read_recovery(&self) -> Option<Vec<u8>> {
            self.recovery.lock().expect("recovery").clone()
        }

        fn write_recovery(&self, contents: &[u8]) -> Result<(), String> {
            *self.recovery.lock().expect("recovery") = Some(contents.to_vec());
            Ok(())
        }

        fn discard_recovery(&self) {
            *self.recovery.lock().expect("recovery") = None;
        }
    }

    fn service() -> (FileService, FakeBackend) {
        let backend = FakeBackend::default();
        (FileService::new(Box::new(backend.clone())), backend)
    }

    #[test]
    fn repeated_requests_coalesce_into_one_recovery_write() {
        let mut autosave = AutosaveState::default();
        autosave.trigger();
        autosave.trigger();
        assert_eq!(
            autosave.observe(7, true, false, false),
            AutosaveStep::WriteRecovery,
        );
        autosave.recovery_written();
        // The same revision is not written again, and there is no document.
        assert_eq!(autosave.observe(7, true, false, false), AutosaveStep::Idle);
        // Edits alone do not save; the next lifecycle request does.
        assert_eq!(autosave.observe(8, true, false, false), AutosaveStep::Idle);
        autosave.trigger();
        assert_eq!(
            autosave.observe(8, true, false, false),
            AutosaveStep::WriteRecovery,
        );
    }

    #[test]
    fn a_document_save_starts_only_when_idle_and_never_repeats() {
        let mut autosave = AutosaveState::default();
        autosave.trigger();
        assert_eq!(autosave.observe(3, true, true, true), AutosaveStep::Idle);
        assert_eq!(
            autosave.observe(3, true, false, true),
            AutosaveStep::SaveDocument,
        );
        autosave.document_started();
        // While the save is in flight nothing else starts.
        assert_eq!(autosave.observe(3, true, true, true), AutosaveStep::Idle);
    }

    #[test]
    fn a_finished_save_with_newer_edits_falls_back_to_recovery() {
        let mut autosave = AutosaveState::default();
        autosave.trigger();
        assert_eq!(
            autosave.observe(3, true, false, true),
            AutosaveStep::SaveDocument,
        );
        autosave.document_started();
        // The save completed, but a newer edit is still unsaved.
        assert_eq!(
            autosave.observe(4, true, false, true),
            AutosaveStep::WriteRecovery,
        );
        autosave.recovery_written();
        assert_eq!(autosave.observe(4, true, false, true), AutosaveStep::Idle);
    }

    #[test]
    fn a_clean_document_needs_no_recovery() {
        let mut autosave = AutosaveState::default();
        autosave.trigger();
        assert_eq!(autosave.observe(5, false, false, true), AutosaveStep::Idle);
        assert!(!autosave.has_recovery());
    }

    #[test]
    fn restoring_replaces_the_project_and_discards_the_copy() {
        let (files, backend) = service();
        backend.write_recovery(b"copy").expect("write");
        let mut prompt = RecoveryPrompt::default();
        prompt.offer(Project::default());
        let mut state = GuiState::default();
        apply_recovery_choice(RecoveryChoice::Restore, &mut prompt, &mut state, &files);
        assert!(!prompt.is_open());
        assert_eq!(backend.read_recovery(), None);
        assert_eq!(state.message, "restored unsaved work");
    }

    #[test]
    fn discarding_keeps_the_current_project_and_deletes_the_copy() {
        let (files, backend) = service();
        backend.write_recovery(b"copy").expect("write");
        let mut prompt = RecoveryPrompt::default();
        prompt.offer(Project::default());
        let mut state = GuiState::default();
        let project = state.project.clone();
        apply_recovery_choice(RecoveryChoice::Discard, &mut prompt, &mut state, &files);
        assert!(!prompt.is_open());
        assert_eq!(backend.read_recovery(), None);
        assert_eq!(state.project, project);
        assert_eq!(state.message, "discarded the recovery copy");
    }
}
