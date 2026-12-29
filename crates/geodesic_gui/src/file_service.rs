//! Asynchronous, content-based file requests shared by every platform backend.
//!
//! A request starts the platform interaction, and [`FileService::poll`]
//! delivers its outcome on a later frame. Desktop's native picker blocks while
//! it is open; Android's SAF picker is asynchronous. Outcomes carry bytes
//! instead of paths: a `.ggb` project is a ZIP
//! archive, not UTF-8 text, and Android returns content URIs rather than
//! filesystem paths.

use crate::document;
use crate::state::{DocumentId, GuiState};
use bevy::prelude::Resource;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::PathBuf;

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

/// Image format selected for an export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExportFormat {
    /// Scalable Vector Graphics.
    Svg,
    /// Portable Network Graphics.
    Png,
}

/// Where a save or export writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileTarget {
    /// Reuse the backend's last location for this kind when it has one.
    Current,
    /// Always ask the user for a location.
    New,
    /// Write to this document location without opening a picker.
    Bound(FileLocation),
}

/// Opaque location owned by a platform file provider.
///
/// Desktop locations are paths; Android locations are SAF URI strings. The
/// GUI never parses or derives one location from another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileLocation {
    /// Native desktop path.
    Path(PathBuf),
    /// Android Storage Access Framework URI.
    Uri(String),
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
    /// Write without a picker only when a backend can identify the document.
    /// Current platform backends cancel because no reliable identity is available.
    SaveExisting {
        /// Default file name if a location is ever needed.
        suggested_name: String,
        /// Project document bytes.
        contents: Vec<u8>,
    },
    /// Write an image, optionally reusing the last location for its format.
    Export {
        /// Format of the rendered bytes.
        format: ExportFormat,
        /// Default file name shown by the picker.
        suggested_name: String,
        /// Rendered image bytes.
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
/// Open carries the document bytes, display name, and opaque location; save and
/// export carry the display name the platform resolved for the written document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileOutcome {
    /// A document was read successfully.
    Opened {
        /// Display name reported by the platform.
        name: String,
        /// Raw document bytes.
        bytes: Vec<u8>,
        /// Opaque platform location of the opened document.
        location: FileLocation,
    },
    /// A project document was written.
    Saved {
        /// Display name reported by the platform.
        name: String,
        /// Opaque platform location that was written.
        location: FileLocation,
    },
    /// An image was written.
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
    pub(crate) revision: Option<u64>,
    pub(crate) outcome: FileOutcome,
}

/// A platform file picker.
///
/// [`FileBackend::start`] may block for a native picker or complete the request
/// on another thread; [`FileBackend::poll`] drains completed requests from the GUI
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
    /// default.
    ///
    /// # Errors
    ///
    /// Returns a user-facing error when the recovery location cannot be read.
    fn read_recovery(&self) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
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

    /// Whether the backend provides storage for periodic recovery snapshots.
    fn supports_recovery(&self) -> bool {
        false
    }

    /// Whether each process writes separately from any copy offered at startup.
    fn recovery_isolated(&self) -> bool {
        false
    }

    /// Deletes the recovery copy, if one exists.
    ///
    /// # Errors
    ///
    /// Returns a user-facing error when the recovery copy cannot be discarded.
    fn discard_recovery(&self) -> Result<(), String> {
        Ok(())
    }
}

/// A save waiting behind the in-flight interaction.
#[derive(Clone, Debug, PartialEq, Eq)]
struct QueuedSave {
    document: DocumentId,
    request: FileRequest,
    revision: Option<u64>,
}

/// Bevy resource owning the backend and the one in-flight request.
#[derive(Resource)]
pub(crate) struct FileService {
    backend: Box<dyn FileBackend>,
    pending: Option<FileKind>,
    /// Document the in-flight request belongs to; `None` for Open.
    pending_document: Option<DocumentId>,
    pending_revision: Option<u64>,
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
            pending_revision: None,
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
    #[cfg(test)]
    pub(crate) fn request_save(
        &mut self,
        document: DocumentId,
        suggested_name: String,
        contents: Vec<u8>,
        target: FileTarget,
    ) -> bool {
        self.request_save_revision(document, suggested_name, contents, target, None)
    }

    fn request_save_revision(
        &mut self,
        document: DocumentId,
        suggested_name: String,
        contents: Vec<u8>,
        target: FileTarget,
        revision: Option<u64>,
    ) -> bool {
        self.queue_save(
            document,
            FileRequest::Save {
                suggested_name,
                contents,
                target,
            },
            revision,
        )
    }

    /// Requests a save of one document to its last location only, never a
    /// picker.
    #[cfg(test)]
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
            None,
        )
    }

    /// Starts a save, or queues it behind the in-flight save.
    fn queue_save(
        &mut self,
        document: DocumentId,
        request: FileRequest,
        revision: Option<u64>,
    ) -> bool {
        match self.pending {
            None => {
                let started = self.start(request, Some(document));
                self.pending_revision = revision;
                started
            }
            Some(FileKind::Save) => {
                self.queued_saves
                    .retain(|queued| queued.document != document);
                self.queued_saves.push_back(QueuedSave {
                    document,
                    request,
                    revision,
                });
                true
            }
            Some(FileKind::Open | FileKind::Export) => false,
        }
    }

    /// Requests an image export of one document.
    pub(crate) fn request_export(
        &mut self,
        document: DocumentId,
        format: ExportFormat,
        suggested_name: String,
        contents: Vec<u8>,
        target: FileTarget,
    ) -> bool {
        self.start(
            FileRequest::Export {
                format,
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
            revision: self.pending_revision.take(),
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
        self.pending_revision = queued.revision;
        self.backend.start(queued.request);
    }

    /// Reads the recovery copy an interrupted session left behind.
    pub(crate) fn read_recovery(&self) -> Result<Option<Vec<u8>>, String> {
        self.backend.read_recovery()
    }

    /// Writes or replaces the recovery copy.
    pub(crate) fn write_recovery(&self, contents: &[u8]) -> Result<(), String> {
        self.backend.write_recovery(contents)
    }

    pub(crate) fn recovery_isolated(&self) -> bool {
        self.backend.recovery_isolated()
    }

    pub(crate) fn supports_recovery(&self) -> bool {
        self.backend.supports_recovery()
    }

    /// Deletes the recovery copy, if one exists.
    pub(crate) fn discard_recovery(&self) -> Result<(), String> {
        self.backend.discard_recovery()
    }
}

/// Renders and starts an export for the active document and its visible view.
pub(crate) fn export_document(
    state: &mut GuiState,
    files: &mut FileService,
    view: &crate::geodesic_presentation::ViewSpec,
    format: ExportFormat,
    target: FileTarget,
) {
    if files.is_busy() {
        state.set_error(state.text("file-operation-busy"));
        return;
    }
    if !state.project_is_editable() {
        state.set_error(state.text("invalid-lisp-draft"));
        return;
    }
    let (rendered, name) = match format {
        ExportFormat::Svg => (
            document::export_svg(&state.project, view),
            document::svg_file_name(state.document_name.as_deref()),
        ),
        ExportFormat::Png => (
            document::export_png(&state.project, view),
            document::png_file_name(state.document_name.as_deref()),
        ),
    };
    match rendered {
        Ok(contents) => {
            if !files.request_export(state.workspace.active_id(), format, name, contents, target) {
                state.set_error(state.text("file-operation-busy"));
            }
        }
        Err(error) => {
            state.set_error(state.text_args("error-prefix", &[("error", error)]));
        }
    }
}

/// Applies one completed request to the GUI state.
///
/// Cancellation leaves the document and its message untouched; failures and
/// invalid documents report an error without replacing the current project.
pub(crate) fn apply_outcome(state: &mut GuiState, completion: FileCompletion) {
    let FileCompletion {
        document,
        revision,
        outcome,
    } = completion;
    match outcome {
        FileOutcome::Opened {
            name,
            bytes,
            location,
        } => match document::load_project(&name, &bytes) {
            Ok((project, message)) => state.open_document(project, name, location, message),
            Err(error) => {
                state.set_error(state.text_args("error-prefix", &[("error", error)]));
            }
        },
        FileOutcome::Saved { name, location } => {
            apply_saved(state, document, revision, &name, location);
        }
        FileOutcome::Exported { name } => {
            state.set_info(state.text_args("exported", &[("name", name)]));
        }
        FileOutcome::Cancelled { kind } => apply_interrupted_save(state, document, kind, None),
        FileOutcome::Failed { kind, message } => {
            apply_interrupted_save(state, document, kind, Some(&message));
        }
    }
}

/// Applies a completed save to the document that requested it.
fn apply_saved(
    state: &mut GuiState,
    document: Option<DocumentId>,
    revision: Option<u64>,
    name: &str,
    location: FileLocation,
) {
    let Some(id) = document else {
        state.set_info(state.text_args("saved", &[("name", name.to_owned())]));
        return;
    };
    if let Some(open) = state.workspace.document_mut(id) {
        if let Some(revision) = revision {
            open.persisted_revision = revision;
        }
        open.document_name = Some(name.to_owned());
        open.file_location = Some(location);
    }
    state.set_info(state.text_args("saved", &[("name", name.to_owned())]));
    if state.close_after_save == Some(id) {
        state.close_after_save = None;
        match state
            .workspace
            .document(id)
            .map(|document| document.is_dirty() || !document.project_is_editable())
        {
            Some(false) => {
                state.workspace.close(id);
            }
            Some(true) => {
                let suffix = state.text("kept-newer-changes");
                let _ = write!(state.message, "; {suffix}");
            }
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
        state.set_error(state.text_args("error-prefix", &[("error", message.to_owned())]));
    }
    if kind != FileKind::Save {
        return;
    }
    let Some(id) = document else {
        return;
    };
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
    if state
        .workspace
        .document(id)
        .is_some_and(|document| document.is_dirty() || !document.project_is_editable())
    {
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
                state.set_error(state.text("wait-for-file-before-close"));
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
    if !document.project_is_editable() {
        state.set_error(state.text("resolve-save-draft"));
        return false;
    }
    let suggested_name = document::project_file_name(document.document_name.as_deref());
    let contents = match document::save_project(&document.project) {
        Ok(contents) => contents,
        Err(error) => {
            state.set_error(state.text_args("error-prefix", &[("error", error)]));
            return false;
        }
    };
    let target = if choose_path {
        FileTarget::New
    } else {
        document
            .file_location
            .clone()
            .map_or(FileTarget::New, FileTarget::Bound)
    };
    let revision = document.edit_revision;
    if files.request_save_revision(id, suggested_name, contents, target, Some(revision)) {
        return true;
    }
    state.set_error(state.text("file-dialog-open"));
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
#[path = "file_service_tests.rs"]
mod file_service_tests;
