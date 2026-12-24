//! Asynchronous, content-based file requests shared by every platform backend.
//!
//! The Bevy loop never blocks on a file picker. A request starts the platform
//! interaction, and [`FileService::poll`] delivers its outcome on a later
//! frame. Outcomes carry bytes instead of paths: a `.ggb` project is a ZIP
//! archive, not UTF-8 text, and Android returns content URIs rather than
//! filesystem paths.

use crate::document;
use crate::state::{Document, DocumentId, GuiState};
use bevy::prelude::Resource;
use std::collections::VecDeque;

/// The kind of file interaction behind a request or outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// Read an existing project or `GeoGebra` archive.
    Open,
    /// Write the project document.
    Save,
    /// Write an SVG rendering.
    Export,
}

/// Where a save or export writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileTarget {
    /// Reuse the backend's last location for this kind when it has one.
    Current,
    /// Always ask the user for a location.
    New,
}

/// One platform-independent file interaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileRequest {
    /// Ask the user for a project or `GeoGebra` archive.
    Open,
    /// Write project text, optionally reusing the last location.
    Save {
        /// Default file name shown by the picker.
        suggested_name: String,
        /// Project document bytes.
        contents: Vec<u8>,
        /// Whether the backend may reuse its last location.
        target: FileTarget,
    },
    /// Write project text only to the backend's last location.
    ///
    /// Automatic saves use this so a pause can never open a file picker. The
    /// backend reports [`FileOutcome::Cancelled`] when it has no location.
    SaveExisting {
        /// Default file name if a location is ever needed.
        suggested_name: String,
        /// Project document bytes.
        contents: Vec<u8>,
    },
    /// Write an SVG rendering, optionally reusing the last location.
    Export {
        /// Default file name shown by the picker.
        suggested_name: String,
        /// SVG document bytes.
        contents: Vec<u8>,
        /// Whether the backend may reuse its last location.
        target: FileTarget,
    },
}

impl FileRequest {
    /// The kind of interaction this request performs.
    #[must_use]
    pub const fn kind(&self) -> FileKind {
        match self {
            Self::Open => FileKind::Open,
            Self::Save { .. } | Self::SaveExisting { .. } => FileKind::Save,
            Self::Export { .. } => FileKind::Export,
        }
    }
}

/// A completed file interaction.
///
/// Open carries the document bytes and its display name; save and export carry
/// the display name the platform resolved for the written document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileOutcome {
    /// A document was read successfully.
    Opened {
        /// Display name reported by the platform.
        name: String,
        /// Raw document bytes.
        bytes: Vec<u8>,
    },
    /// A project document was written.
    Saved {
        /// Display name reported by the platform.
        name: String,
    },
    /// An SVG rendering was written.
    Exported {
        /// Display name reported by the platform.
        name: String,
    },
    /// The user dismissed the picker.
    Cancelled {
        /// Interaction that was dismissed.
        kind: FileKind,
    },
    /// The platform or the document could not complete the interaction.
    Failed {
        /// Interaction that failed.
        kind: FileKind,
        /// User-facing reason.
        message: String,
    },
}

/// One completed request and the document it belongs to.
///
/// Open has no document yet: its outcome creates or replaces one and its tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileCompletion {
    /// Document the request was made for; `None` for Open.
    pub(crate) document: Option<DocumentId>,
    pub(crate) outcome: FileOutcome,
}

/// A platform file picker.
///
/// [`FileBackend::start`] must return promptly and may complete the request on
/// another thread; [`FileBackend::poll`] drains completed requests from the GUI
/// thread. Implementations keep whatever location identity their platform
/// needs (a filesystem path on desktop, a content URI on Android).
pub trait FileBackend: Send + Sync {
    /// Starts one interaction. The matching outcome is delivered by [`Self::poll`].
    fn start(&self, request: FileRequest);

    /// Returns the next completed interaction, if any.
    fn poll(&self) -> Option<FileOutcome>;

    /// Reads the recovery copy an interrupted session left behind.
    ///
    /// Backends without a recovery location return `None`, which is also the
    /// default. Android keeps the copy in the application cache directory.
    fn read_recovery(&self) -> Option<Vec<u8>> {
        None
    }

    /// Writes or replaces the recovery copy.
    ///
    /// # Errors
    ///
    /// Returns a user-facing error when the backend has no recovery location
    /// or the copy cannot be written.
    fn write_recovery(&self, _contents: &[u8]) -> Result<(), String> {
        Err("recovery copies are not supported on this platform".to_owned())
    }

    /// Deletes the recovery copy, if one exists.
    fn discard_recovery(&self) {}
}

/// A save waiting behind the in-flight interaction.
#[derive(Clone, Debug, PartialEq, Eq)]
struct QueuedSave {
    document: DocumentId,
    request: FileRequest,
}

/// Bevy resource owning the backend and the one in-flight request.
#[derive(Resource)]
pub(crate) struct FileService {
    backend: Box<dyn FileBackend>,
    pending: Option<FileKind>,
    /// Document the in-flight request belongs to; `None` for Open.
    pending_document: Option<DocumentId>,
    /// Saves waiting for the in-flight save, in request order.
    ///
    /// Saves never run concurrently. A newer request for the same document
    /// replaces that document's queued save, so Save All keeps every document
    /// while an ordinary repeated save cannot pile up stale contents.
    queued_saves: VecDeque<QueuedSave>,
}

impl FileService {
    pub(crate) fn new(backend: Box<dyn FileBackend>) -> Self {
        Self {
            backend,
            pending: None,
            pending_document: None,
            queued_saves: VecDeque::new(),
        }
    }

    /// Whether a picker interaction is waiting for its outcome.
    #[must_use]
    pub(crate) const fn is_busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Starts one request unless another is already in flight.
    fn start(&mut self, request: FileRequest, document: Option<DocumentId>) -> bool {
        if self.pending.is_some() {
            return false;
        }
        self.pending = Some(request.kind());
        self.pending_document = document;
        self.backend.start(request);
        true
    }

    /// Requests a project or archive to open.
    pub(crate) fn request_open(&mut self) -> bool {
        self.start(FileRequest::Open, None)
    }

    /// Requests a save of one document, reusing or choosing a location as
    /// `target` says.
    ///
    /// A save requested while another save is in flight is queued, not
    /// dropped: the newest request for that document replaces its queued one
    /// and starts when the current save completes. A save still cannot jump
    /// ahead of an open or export interaction.
    pub(crate) fn request_save(
        &mut self,
        document: DocumentId,
        suggested_name: String,
        contents: Vec<u8>,
        target: FileTarget,
    ) -> bool {
        self.queue_save(
            document,
            FileRequest::Save {
                suggested_name,
                contents,
                target,
            },
        )
    }

    /// Requests a save of one document to its last location only, never a
    /// picker.
    pub(crate) fn request_save_existing(
        &mut self,
        document: DocumentId,
        suggested_name: String,
        contents: Vec<u8>,
    ) -> bool {
        self.queue_save(
            document,
            FileRequest::SaveExisting {
                suggested_name,
                contents,
            },
        )
    }

    /// Starts a save, or queues it behind the in-flight save.
    fn queue_save(&mut self, document: DocumentId, request: FileRequest) -> bool {
        match self.pending {
            None => self.start(request, Some(document)),
            Some(FileKind::Save) => {
                self.queued_saves
                    .retain(|queued| queued.document != document);
                self.queued_saves
                    .push_back(QueuedSave { document, request });
                true
            }
            Some(FileKind::Open | FileKind::Export) => false,
        }
    }

    /// Requests an SVG export of one document.
    pub(crate) fn request_export(
        &mut self,
        document: DocumentId,
        suggested_name: String,
        contents: Vec<u8>,
        target: FileTarget,
    ) -> bool {
        self.start(
            FileRequest::Export {
                suggested_name,
                contents,
                target,
            },
            Some(document),
        )
    }

    /// Returns the next completed request and marks the service idle.
    pub(crate) fn poll(&mut self) -> Option<FileCompletion> {
        let outcome = self.backend.poll()?;
        self.pending = None;
        Some(FileCompletion {
            document: self.pending_document.take(),
            outcome,
        })
    }

    /// Starts the save queued behind the finished one.
    ///
    /// Call this after applying the finished outcome, so the queued request
    /// cannot overtake the state it was queued for.
    pub(crate) fn start_queued_save(&mut self) {
        if self.pending.is_some() {
            return;
        }
        let Some(queued) = self.queued_saves.pop_front() else {
            return;
        };
        self.pending = Some(queued.request.kind());
        self.pending_document = Some(queued.document);
        self.backend.start(queued.request);
    }

    /// Reads the recovery copy an interrupted session left behind.
    pub(crate) fn read_recovery(&self) -> Option<Vec<u8>> {
        self.backend.read_recovery()
    }

    /// Writes or replaces the recovery copy.
    pub(crate) fn write_recovery(&self, contents: &[u8]) -> Result<(), String> {
        self.backend.write_recovery(contents)
    }

    /// Deletes the recovery copy, if one exists.
    pub(crate) fn discard_recovery(&self) {
        self.backend.discard_recovery();
    }
}

/// Applies one completed request to the GUI state.
///
/// Cancellation leaves the document and its message untouched; failures and
/// invalid documents report an error without replacing the current project.
pub(crate) fn apply_outcome(state: &mut GuiState, completion: FileCompletion) {
    let FileCompletion { document, outcome } = completion;
    match outcome {
        FileOutcome::Opened { name, bytes } => match document::load_project(&name, &bytes) {
            Ok((project, message)) => state.open_document(project, name, message),
            Err(error) => state.message = format!("error: {error}"),
        },
        FileOutcome::Saved { name } => apply_saved(state, document, &name),
        FileOutcome::Exported { name } => state.message = format!("exported {name}"),
        FileOutcome::Cancelled { kind } => apply_interrupted_save(state, document, kind, None),
        FileOutcome::Failed { kind, message } => {
            apply_interrupted_save(state, document, kind, Some(&message));
        }
    }
}

/// Applies a completed save to the document that requested it.
fn apply_saved(state: &mut GuiState, document: Option<DocumentId>, name: &str) {
    let Some(id) = document else {
        state.message = format!("saved {name}");
        return;
    };
    if let Some(open) = state.workspace.document_mut(id) {
        open.finish_save(true);
        open.document_name = Some(name.to_owned());
    }
    state.message = format!("saved {name}");
    if state.close_after_save == Some(id) {
        state.close_after_save = None;
        match state.workspace.document(id).map(Document::is_dirty) {
            Some(false) => {
                state.workspace.close(id);
            }
            Some(true) => state.message.push_str("; kept newer changes"),
            None => {}
        }
    }
}

/// Clears the save marker of an interrupted save and keeps its document open.
fn apply_interrupted_save(
    state: &mut GuiState,
    document: Option<DocumentId>,
    kind: FileKind,
    error: Option<&str>,
) {
    if let Some(message) = error {
        state.message = format!("error: {message}");
    }
    if kind != FileKind::Save {
        return;
    }
    let Some(id) = document else {
        return;
    };
    if let Some(open) = state.workspace.document_mut(id) {
        open.finish_save(false);
    }
    if state.close_after_save == Some(id) {
        state.close_after_save = None;
    }
}

/// The user's answer to a dirty tab close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseChoice {
    /// Write the document, then close it.
    Save,
    /// Close it and lose its changes.
    Discard,
    /// Keep it open.
    Cancel,
}

/// Asks to close a tab: dirty documents wait for a choice, clean ones close.
pub(crate) fn request_close(state: &mut GuiState, id: DocumentId) {
    if state.workspace.document(id).is_some_and(Document::is_dirty) {
        state.close_prompt = Some(id);
    } else {
        state.workspace.close(id);
    }
}

/// Applies the user's answer to a dirty tab close.
///
/// Save waits for the in-flight file interaction instead of queueing behind it:
/// the tab then closes on the outcome of exactly that save.
pub(crate) fn apply_close_choice(
    state: &mut GuiState,
    files: &mut FileService,
    id: DocumentId,
    choice: CloseChoice,
) {
    match choice {
        CloseChoice::Cancel => {
            if state.close_prompt == Some(id) {
                state.close_prompt = None;
            }
        }
        CloseChoice::Discard => {
            if state.close_prompt == Some(id) {
                state.close_prompt = None;
            }
            state.workspace.close(id);
        }
        CloseChoice::Save => {
            if files.is_busy() {
                "wait for the current file operation before closing".clone_into(&mut state.message);
            } else if save_document(state, files, id, false) {
                if state.close_prompt == Some(id) {
                    state.close_prompt = None;
                }
                state.close_after_save = Some(id);
            }
        }
    }
}

/// Saves one document, optionally forcing a location picker.
///
/// Returns whether the save was started or queued.
pub(crate) fn save_document(
    state: &mut GuiState,
    files: &mut FileService,
    id: DocumentId,
    choose_path: bool,
) -> bool {
    let Some(document) = state.workspace.document(id) else {
        return false;
    };
    let suggested_name = document::project_file_name(document.document_name.as_deref());
    let contents = match document::save_project(&document.project) {
        Ok(contents) => contents,
        Err(error) => {
            state.message = format!("error: {error}");
            return false;
        }
    };
    let target = if choose_path
        || document.document_name.is_none()
        || document
            .document_name
            .as_deref()
            .is_some_and(document::is_archive_name)
    {
        FileTarget::New
    } else {
        FileTarget::Current
    };
    if let Some(document) = state.workspace.document_mut(id) {
        document.begin_save();
    }
    if files.request_save(id, suggested_name, contents, target) {
        return true;
    }
    if let Some(document) = state.workspace.document_mut(id) {
        document.abandon_save();
    }
    "a file dialog is already open".clone_into(&mut state.message);
    false
}

/// Saves every dirty document in tab order. Returns how many were started.
pub(crate) fn save_all(state: &mut GuiState, files: &mut FileService) -> usize {
    let ids = state.workspace.dirty_ids();
    let mut started = 0;
    for id in ids {
        if !save_document(state, files, id, false) {
            break;
        }
        started += 1;
    }
    started
}

/// Fallback backend for entry points which did not install a platform one.
#[cfg(target_os = "android")]
#[derive(Default)]
pub(crate) struct UnavailableFileBackend {
    outcomes: Mutex<VecDeque<FileOutcome>>,
}

#[cfg(target_os = "android")]
impl FileBackend for UnavailableFileBackend {
    fn start(&self, request: FileRequest) {
        lock(&self.outcomes).push_back(FileOutcome::Failed {
            kind: request.kind(),
            message: "no file picker is available".to_owned(),
        });
    }

    fn poll(&self) -> Option<FileOutcome> {
        lock(&self.outcomes).pop_front()
    }
}

#[cfg(any(test, target_os = "android"))]
use std::sync::{Mutex, MutexGuard, PoisonError};

#[cfg(any(test, target_os = "android"))]
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::{
        CloseChoice, FileBackend, FileCompletion, FileKind, FileOutcome, FileRequest, FileService,
        FileTarget, apply_close_choice, apply_outcome, lock, request_close, save_all,
    };
    use crate::geodesic_document::Project;
    use crate::state::{DocumentId, GuiState};
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    /// Backend whose outcomes the test completes by hand.
    #[derive(Default, Clone)]
    struct FakeFileBackend {
        requests: Arc<Mutex<Vec<FileRequest>>>,
        outcomes: Arc<Mutex<VecDeque<FileOutcome>>>,
    }

    impl FakeFileBackend {
        fn requests(&self) -> Vec<FileRequest> {
            lock(&self.requests).clone()
        }

        fn complete(&self, outcome: FileOutcome) {
            lock(&self.outcomes).push_back(outcome);
        }
    }

    impl FileBackend for FakeFileBackend {
        fn start(&self, request: FileRequest) {
            lock(&self.requests).push(request);
        }

        fn poll(&self) -> Option<FileOutcome> {
            lock(&self.outcomes).pop_front()
        }
    }

    /// A project that differs from [`Project::default`].
    fn changed_project() -> Project {
        let mut project = Project::default();
        project.canvas.grid = !project.canvas.grid;
        project
    }

    fn service() -> (FileService, FakeFileBackend) {
        let backend = FakeFileBackend::default();
        (FileService::new(Box::new(backend.clone())), backend)
    }

    /// A completion for a request made for one document.
    fn completion(document: Option<DocumentId>, outcome: FileOutcome) -> FileCompletion {
        FileCompletion { document, outcome }
    }

    /// Two open documents, with the first one active.
    fn two_documents() -> (GuiState, DocumentId, DocumentId) {
        let mut state = GuiState::default();
        let first = state.workspace.active_id();
        let second = state.workspace.new_untitled();
        assert!(state.workspace.activate(first));
        (state, first, second)
    }

    /// One dirty document with no persisted name.
    fn dirty_document() -> (GuiState, DocumentId) {
        let mut state = GuiState::default();
        state.sync_lisp_draft();
        let id = state.workspace.active_id();
        (state, id)
    }

    /// Asserts one dispatched save request for `project`.
    fn assert_save_request(request: &FileRequest, name: &str, project: &Project) {
        assert_eq!(
            request,
            &FileRequest::Save {
                suggested_name: name.to_owned(),
                contents: crate::geodesic_io::save(project)
                    .expect("project serializes")
                    .into_bytes(),
                target: FileTarget::Current,
            },
        );
    }

    /// Completes the in-flight save, applies it, and starts the next queued one.
    fn complete_save(
        state: &mut GuiState,
        files: &mut FileService,
        backend: &FakeFileBackend,
        name: &str,
    ) -> DocumentId {
        backend.complete(FileOutcome::Saved {
            name: name.to_owned(),
        });
        let outcome = files.poll().expect("save outcome");
        let document = outcome.document.expect("save has a document");
        apply_outcome(state, outcome);
        files.start_queued_save();
        document
    }

    #[test]
    fn requests_wait_for_the_previous_outcome() {
        let (mut service, backend) = service();
        let document = GuiState::default().workspace.active_id();
        assert!(service.request_open());
        assert!(service.is_busy());
        assert!(!service.request_save(
            document,
            "diagram.geodesic.lisp".to_owned(),
            b"project".to_vec(),
            FileTarget::New,
        ));
        assert_eq!(backend.requests(), vec![FileRequest::Open]);
        assert_eq!(service.poll(), None);

        backend.complete(FileOutcome::Cancelled {
            kind: FileKind::Open,
        });
        assert_eq!(
            service.poll(),
            Some(completion(
                None,
                FileOutcome::Cancelled {
                    kind: FileKind::Open
                }
            )),
        );
        assert!(!service.is_busy());
        assert!(service.request_export(
            document,
            "diagram.svg".to_owned(),
            b"<svg/>".to_vec(),
            FileTarget::New
        ));
        assert_eq!(backend.requests().len(), 2);
    }

    #[test]
    fn saves_serialise_behind_the_in_flight_save() {
        let (mut service, backend) = service();
        let document = GuiState::default().workspace.active_id();
        assert!(service.request_save(
            document,
            "first.geodesic.lisp".to_owned(),
            b"first".to_vec(),
            FileTarget::Current,
        ));
        // A second save waits instead of racing the first write.
        assert!(service.request_save(
            document,
            "second.geodesic.lisp".to_owned(),
            b"second".to_vec(),
            FileTarget::New,
        ));
        assert_eq!(backend.requests().len(), 1);

        backend.complete(FileOutcome::Saved {
            name: "first.geodesic.lisp".to_owned(),
        });
        assert_eq!(
            service.poll(),
            Some(completion(
                Some(document),
                FileOutcome::Saved {
                    name: "first.geodesic.lisp".to_owned()
                }
            )),
        );
        service.start_queued_save();
        assert_eq!(
            backend.requests()[1],
            FileRequest::Save {
                suggested_name: "second.geodesic.lisp".to_owned(),
                contents: b"second".to_vec(),
                target: FileTarget::New,
            },
        );
    }

    #[test]
    fn existing_only_saves_serialise_with_ordinary_saves() {
        let (mut service, backend) = service();
        let document = GuiState::default().workspace.active_id();
        assert!(service.request_save(
            document,
            "first.geodesic.lisp".to_owned(),
            b"first".to_vec(),
            FileTarget::Current,
        ));
        let queued = service.request_save_existing(
            document,
            "recovery.geodesic.lisp".to_owned(),
            b"automatic".to_vec(),
        );
        assert!(queued);
        backend.complete(FileOutcome::Saved {
            name: "first.geodesic.lisp".to_owned(),
        });
        assert!(service.poll().is_some());
        service.start_queued_save();
        assert_eq!(
            backend.requests()[1],
            FileRequest::SaveExisting {
                suggested_name: "recovery.geodesic.lisp".to_owned(),
                contents: b"automatic".to_vec(),
            },
        );
    }

    #[test]
    fn the_newest_queued_save_replaces_the_older_one_for_its_document() {
        let (mut service, backend) = service();
        let document = GuiState::default().workspace.active_id();
        assert!(service.request_save(
            document,
            "first.geodesic.lisp".to_owned(),
            b"first".to_vec(),
            FileTarget::Current,
        ));
        assert!(service.request_save(
            document,
            "second.geodesic.lisp".to_owned(),
            b"second".to_vec(),
            FileTarget::New,
        ));
        assert!(service.request_save(
            document,
            "third.geodesic.lisp".to_owned(),
            b"third".to_vec(),
            FileTarget::New,
        ));
        backend.complete(FileOutcome::Saved {
            name: "first.geodesic.lisp".to_owned(),
        });
        assert!(service.poll().is_some());
        service.start_queued_save();
        assert_eq!(
            backend.requests()[1],
            FileRequest::Save {
                suggested_name: "third.geodesic.lisp".to_owned(),
                contents: b"third".to_vec(),
                target: FileTarget::New,
            },
        );
        assert_eq!(backend.requests().len(), 2);
    }

    #[test]
    fn queued_saves_for_different_documents_are_all_kept() {
        let (mut service, backend) = service();
        let (_state, first, second) = two_documents();
        assert!(service.request_save(
            first,
            "first.geodesic.lisp".to_owned(),
            b"first".to_vec(),
            FileTarget::Current,
        ));
        assert!(service.request_save(
            second,
            "second.geodesic.lisp".to_owned(),
            b"second".to_vec(),
            FileTarget::Current,
        ));
        assert_eq!(backend.requests().len(), 1);

        backend.complete(FileOutcome::Saved {
            name: "first.geodesic.lisp".to_owned(),
        });
        assert_eq!(service.poll().expect("first outcome").document, Some(first));
        service.start_queued_save();
        assert_eq!(
            backend.requests()[1],
            FileRequest::Save {
                suggested_name: "second.geodesic.lisp".to_owned(),
                contents: b"second".to_vec(),
                target: FileTarget::Current,
            },
        );
    }

    #[test]
    fn save_requests_carry_contents_and_target() {
        let (mut service, backend) = service();
        let document = GuiState::default().workspace.active_id();
        assert!(service.request_save(
            document,
            "diagram.geodesic.lisp".to_owned(),
            b"project".to_vec(),
            FileTarget::Current,
        ));
        assert_eq!(
            backend.requests(),
            vec![FileRequest::Save {
                suggested_name: "diagram.geodesic.lisp".to_owned(),
                contents: b"project".to_vec(),
                target: FileTarget::Current,
            }],
        );
    }

    #[test]
    fn opening_a_valid_document_reuses_the_start_tab() {
        let project = changed_project();
        let bytes = crate::geodesic_io::save(&project)
            .expect("project serializes")
            .into_bytes();
        let mut state = GuiState::default();
        let start = state.workspace.active_id();
        apply_outcome(
            &mut state,
            completion(
                None,
                FileOutcome::Opened {
                    name: "diagram.geodesic.lisp".to_owned(),
                    bytes,
                },
            ),
        );
        assert_eq!(state.workspace.active_id(), start);
        assert_eq!(state.project, project);
        assert_eq!(
            state.document_name.as_deref(),
            Some("diagram.geodesic.lisp"),
        );
        assert!(state.message.contains("opened diagram.geodesic.lisp"));
    }

    #[test]
    fn opening_a_legacy_intersection_project_does_not_mark_it_dirty() {
        let mut state = GuiState::default();
        apply_outcome(
            &mut state,
            completion(
                None,
                FileOutcome::Opened {
                    name: "legacy.geodesic.lisp".to_owned(),
                    bytes: b"(geodesic 13 (point O 0 0) (circle_center_radius c O 2) (line l 0 1 0) (intersection X l c 1))".to_vec(),
                },
            ),
        );
        assert!(!state.workspace.active().is_dirty());
        assert!(state.message.contains("opened legacy.geodesic.lisp"));
    }

    #[test]
    fn opening_two_documents_keeps_two_tabs() {
        let mut state = GuiState::default();
        let first_project = changed_project();
        apply_outcome(
            &mut state,
            completion(
                None,
                FileOutcome::Opened {
                    name: "first.geodesic.lisp".to_owned(),
                    bytes: crate::geodesic_io::save(&first_project)
                        .expect("project serializes")
                        .into_bytes(),
                },
            ),
        );
        let first = state.workspace.active_id();
        apply_outcome(
            &mut state,
            completion(
                None,
                FileOutcome::Opened {
                    name: "second.geodesic.lisp".to_owned(),
                    bytes: crate::geodesic_io::save(&Project::default())
                        .expect("project serializes")
                        .into_bytes(),
                },
            ),
        );
        let second = state.workspace.active_id();
        assert_ne!(first, second);
        assert_eq!(state.workspace.documents().count(), 2);
        assert_eq!(state.document_name.as_deref(), Some("second.geodesic.lisp"));

        // Switching tabs restores the first document exactly.
        assert!(state.workspace.activate(first));
        assert_eq!(state.project, first_project);
        assert_eq!(state.document_name.as_deref(), Some("first.geodesic.lisp"));
    }

    #[test]
    fn invalid_document_bytes_keep_the_project_and_report_an_error() {
        let mut state = GuiState::default();
        let project = state.project.clone();
        apply_outcome(
            &mut state,
            completion(
                None,
                FileOutcome::Opened {
                    name: "broken.geodesic.lisp".to_owned(),
                    bytes: vec![0xff, 0xfe],
                },
            ),
        );
        assert_eq!(state.project, project);
        assert_eq!(state.document_name, None);
        assert!(state.message.starts_with("error:"), "{}", state.message);
    }

    #[test]
    fn cancelled_outcome_leaves_the_document_and_message_untouched() {
        let mut state = GuiState {
            message: "ready".to_owned(),
            ..GuiState::default()
        };
        state.workspace.active_mut().document_name = Some("diagram.geodesic.lisp".to_owned());
        let document = state.workspace.active_id();
        apply_outcome(
            &mut state,
            completion(
                Some(document),
                FileOutcome::Cancelled {
                    kind: FileKind::Save,
                },
            ),
        );
        assert_eq!(
            state.document_name.as_deref(),
            Some("diagram.geodesic.lisp"),
        );
        assert_eq!(state.message, "ready");
    }

    #[test]
    fn failed_outcome_reports_the_backend_message() {
        let mut state = GuiState::default();
        apply_outcome(
            &mut state,
            completion(
                None,
                FileOutcome::Failed {
                    kind: FileKind::Export,
                    message: "could not write diagram.svg".to_owned(),
                },
            ),
        );
        assert_eq!(state.message, "error: could not write diagram.svg");
    }

    #[test]
    fn save_and_export_outcomes_update_the_document_identity() {
        let mut state = GuiState::default();
        let document = state.workspace.active_id();
        apply_outcome(
            &mut state,
            completion(
                Some(document),
                FileOutcome::Saved {
                    name: "diagram.geodesic.lisp".to_owned(),
                },
            ),
        );
        assert_eq!(
            state.document_name.as_deref(),
            Some("diagram.geodesic.lisp"),
        );
        assert_eq!(state.message, "saved diagram.geodesic.lisp");

        apply_outcome(
            &mut state,
            completion(
                Some(document),
                FileOutcome::Exported {
                    name: "diagram.svg".to_owned(),
                },
            ),
        );
        assert_eq!(state.message, "exported diagram.svg");
        assert_eq!(
            state.document_name.as_deref(),
            Some("diagram.geodesic.lisp"),
        );
    }

    #[test]
    fn save_all_saves_every_dirty_document_in_tab_order() {
        let (mut state, first, second) = two_documents();
        for (id, name) in [
            (first, "first.geodesic.lisp"),
            (second, "second.geodesic.lisp"),
        ] {
            let document = state.workspace.document_mut(id).expect("document");
            document.document_name = Some(name.to_owned());
            document.sync_lisp_draft();
        }
        assert!(state.workspace.activate(first));
        let (mut files, backend) = service();

        assert_eq!(save_all(&mut state, &mut files), 2);
        assert_eq!(state.workspace.active_id(), first);
        assert_eq!(backend.requests().len(), 1, "one save runs at a time");
        assert_save_request(
            &backend.requests()[0],
            "first.geodesic.lisp",
            &state.workspace.document(first).expect("first").project,
        );

        assert_eq!(
            complete_save(&mut state, &mut files, &backend, "first.geodesic.lisp"),
            first,
        );
        assert_save_request(
            &backend.requests()[1],
            "second.geodesic.lisp",
            &state.workspace.document(second).expect("second").project,
        );

        assert_eq!(
            complete_save(&mut state, &mut files, &backend, "second.geodesic.lisp"),
            second,
        );
        assert!(!state.workspace.has_dirty());
        assert_eq!(state.workspace.documents().count(), 2);
    }

    #[test]
    fn closing_a_clean_document_closes_it_immediately() {
        let mut state = GuiState::default();
        let id = state.workspace.active_id();
        request_close(&mut state, id);
        assert_eq!(state.close_prompt, None);
        assert!(state.workspace.document(id).is_none());
        assert_eq!(state.workspace.documents().count(), 1);
    }

    #[test]
    fn closing_a_dirty_document_waits_for_cancel_or_discard() {
        let (mut state, id) = dirty_document();
        let (mut files, _backend) = service();
        request_close(&mut state, id);
        assert_eq!(state.close_prompt, Some(id));

        apply_close_choice(&mut state, &mut files, id, CloseChoice::Cancel);
        assert_eq!(state.close_prompt, None);
        assert!(state.workspace.document(id).is_some());

        request_close(&mut state, id);
        apply_close_choice(&mut state, &mut files, id, CloseChoice::Discard);
        assert!(state.workspace.document(id).is_none());
        assert_eq!(state.workspace.documents().count(), 1);
    }

    #[test]
    fn closing_a_dirty_document_can_save_first() {
        let (mut state, id) = dirty_document();
        let (mut files, backend) = service();
        request_close(&mut state, id);
        apply_close_choice(&mut state, &mut files, id, CloseChoice::Save);
        assert_eq!(state.close_after_save, Some(id));
        assert_eq!(backend.requests().len(), 1);

        backend.complete(FileOutcome::Saved {
            name: "untitled.geodesic.lisp".to_owned(),
        });
        let outcome = files.poll().expect("save outcome");
        assert_eq!(outcome.document, Some(id));
        apply_outcome(&mut state, outcome);
        assert_eq!(state.close_after_save, None);
        assert!(state.workspace.document(id).is_none());
        assert_eq!(state.workspace.documents().count(), 1);
    }

    #[test]
    fn closing_save_waits_for_the_in_flight_request() {
        let (mut state, id) = dirty_document();
        let (mut files, backend) = service();
        assert!(files.request_open());
        request_close(&mut state, id);
        apply_close_choice(&mut state, &mut files, id, CloseChoice::Save);
        assert_eq!(state.close_prompt, Some(id), "the prompt stays open");
        assert_eq!(state.close_after_save, None);
        assert_eq!(backend.requests().len(), 1, "no save was queued");
    }

    #[test]
    fn a_failed_close_save_keeps_the_document_open() {
        let (mut state, id) = dirty_document();
        let (mut files, backend) = service();
        request_close(&mut state, id);
        apply_close_choice(&mut state, &mut files, id, CloseChoice::Save);

        backend.complete(FileOutcome::Failed {
            kind: FileKind::Save,
            message: "disk full".to_owned(),
        });
        let outcome = files.poll().expect("save outcome");
        apply_outcome(&mut state, outcome);
        assert_eq!(state.close_after_save, None);
        assert!(state.workspace.document(id).is_some());
        assert!(state.workspace.document(id).expect("document").is_dirty());
        assert_eq!(state.message, "error: disk full");
    }
}
