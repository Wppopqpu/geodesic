//! Asynchronous, content-based file requests shared by every platform backend.
//!
//! The Bevy loop never blocks on a file picker. A request starts the platform
//! interaction, and [`FileService::poll`] delivers its outcome on a later
//! frame. Outcomes carry bytes instead of paths: a `.ggb` project is a ZIP
//! archive, not UTF-8 text, and Android returns content URIs rather than
//! filesystem paths.

use crate::document;
use crate::state::GuiState;
use bevy::prelude::Resource;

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

/// Bevy resource owning the backend and the one in-flight request.
#[derive(Resource)]
pub(crate) struct FileService {
    backend: Box<dyn FileBackend>,
    pending: Option<FileKind>,
    /// Latest save waiting for the in-flight save to finish.
    ///
    /// Saves never run concurrently: a second save replaces this slot and
    /// starts after the current one completes, so an automatic save cannot
    /// race a user-initiated one.
    queued_save: Option<FileRequest>,
}

impl FileService {
    pub(crate) fn new(backend: Box<dyn FileBackend>) -> Self {
        Self {
            backend,
            pending: None,
            queued_save: None,
        }
    }

    /// Whether a picker interaction is waiting for its outcome.
    #[must_use]
    pub(crate) const fn is_busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Starts one request unless another is already in flight.
    ///
    /// Returns false when the request was dropped because the backend is busy
    /// with the previous one.
    pub(crate) fn request(&mut self, request: FileRequest) -> bool {
        if self.pending.is_some() {
            return false;
        }
        self.pending = Some(request.kind());
        self.backend.start(request);
        true
    }

    /// Requests a project or archive to open.
    pub(crate) fn request_open(&mut self) -> bool {
        self.request(FileRequest::Open)
    }

    /// Requests a project save, reusing or choosing a location as `target` says.
    ///
    /// A save requested while another save is in flight is queued, not
    /// dropped: the newest request replaces the queued one and starts when the
    /// current save completes. A save still cannot jump ahead of an open or
    /// export interaction.
    pub(crate) fn request_save(
        &mut self,
        suggested_name: String,
        contents: Vec<u8>,
        target: FileTarget,
    ) -> bool {
        self.queue_save(FileRequest::Save {
            suggested_name,
            contents,
            target,
        })
    }

    /// Requests a project save to the last document only, never a picker.
    pub(crate) fn request_save_existing(
        &mut self,
        suggested_name: String,
        contents: Vec<u8>,
    ) -> bool {
        self.queue_save(FileRequest::SaveExisting {
            suggested_name,
            contents,
        })
    }

    /// Starts a save, or queues it behind the in-flight save.
    fn queue_save(&mut self, request: FileRequest) -> bool {
        match self.pending {
            None => {
                self.pending = Some(FileKind::Save);
                self.backend.start(request);
                true
            }
            Some(FileKind::Save) => {
                self.queued_save = Some(request);
                true
            }
            Some(FileKind::Open | FileKind::Export) => false,
        }
    }

    /// Requests an SVG export, reusing or choosing a location as `target` says.
    pub(crate) fn request_export(
        &mut self,
        suggested_name: String,
        contents: Vec<u8>,
        target: FileTarget,
    ) -> bool {
        self.request(FileRequest::Export {
            suggested_name,
            contents,
            target,
        })
    }

    /// Returns the next completed request and marks the service idle.
    pub(crate) fn poll(&mut self) -> Option<FileOutcome> {
        let outcome = self.backend.poll()?;
        self.pending = None;
        Some(outcome)
    }

    /// Starts the save queued behind the finished one.
    ///
    /// Call this after applying the finished outcome, so the queued request
    /// cannot overtake the state it was queued for.
    pub(crate) fn start_queued_save(&mut self) {
        if self.pending.is_some() {
            return;
        }
        let Some(request) = self.queued_save.take() else {
            return;
        };
        self.pending = Some(request.kind());
        self.backend.start(request);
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
pub(crate) fn apply_outcome(state: &mut GuiState, outcome: FileOutcome) {
    match outcome {
        FileOutcome::Opened { name, bytes } => match document::load_project(&name, &bytes) {
            Ok((project, message)) => {
                state.replace_project(project);
                // A document that was just read is already persisted.
                state.mark_clean();
                state.document_name = Some(name);
                state.message = message;
            }
            Err(error) => state.message = format!("error: {error}"),
        },
        FileOutcome::Saved { name } => {
            state.finish_save(true);
            state.message = format!("saved {name}");
            state.document_name = Some(name);
        }
        FileOutcome::Exported { name } => state.message = format!("exported {name}"),
        FileOutcome::Cancelled { kind } => {
            if kind == FileKind::Save {
                state.finish_save(false);
            }
        }
        FileOutcome::Failed { kind, message } => {
            if kind == FileKind::Save {
                state.finish_save(false);
            }
            state.message = format!("error: {message}");
        }
    }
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

#[cfg(target_os = "android")]
use std::collections::VecDeque;

#[cfg(any(test, target_os = "android"))]
use std::sync::{Mutex, MutexGuard, PoisonError};

#[cfg(any(test, target_os = "android"))]
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::{
        FileBackend, FileKind, FileOutcome, FileRequest, FileService, FileTarget, apply_outcome,
        lock,
    };
    use crate::state::GuiState;
    use geodesic_document::Project;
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

    #[test]
    fn requests_wait_for_the_previous_outcome() {
        let (mut service, backend) = service();
        assert!(service.request_open());
        assert!(service.is_busy());
        assert!(!service.request_save(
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
            Some(FileOutcome::Cancelled {
                kind: FileKind::Open
            }),
        );
        assert!(!service.is_busy());
        assert!(service.request_export(
            "diagram.svg".to_owned(),
            b"<svg/>".to_vec(),
            FileTarget::New
        ));
        assert_eq!(backend.requests().len(), 2);
    }

    #[test]
    fn saves_serialise_behind_the_in_flight_save() {
        let (mut service, backend) = service();
        assert!(service.request_save(
            "first.geodesic.lisp".to_owned(),
            b"first".to_vec(),
            FileTarget::Current,
        ));
        // A second save waits instead of racing the first write.
        assert!(service.request_save(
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
            Some(FileOutcome::Saved {
                name: "first.geodesic.lisp".to_owned()
            }),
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
        assert!(service.request_save(
            "first.geodesic.lisp".to_owned(),
            b"first".to_vec(),
            FileTarget::Current,
        ));
        let queued = service
            .request_save_existing("recovery.geodesic.lisp".to_owned(), b"automatic".to_vec());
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
    fn the_newest_queued_save_replaces_the_older_one() {
        let (mut service, backend) = service();
        assert!(service.request_save(
            "first.geodesic.lisp".to_owned(),
            b"first".to_vec(),
            FileTarget::Current,
        ));
        assert!(service.request_save(
            "second.geodesic.lisp".to_owned(),
            b"second".to_vec(),
            FileTarget::New,
        ));
        assert!(service.request_save(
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
    fn save_requests_carry_contents_and_target() {
        let (mut service, backend) = service();
        assert!(service.request_save(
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
    fn opening_a_valid_document_replaces_the_project() {
        let project = changed_project();
        let bytes = geodesic_io::save(&project).into_bytes();
        let mut state = GuiState::default();
        apply_outcome(
            &mut state,
            FileOutcome::Opened {
                name: "diagram.geodesic.lisp".to_owned(),
                bytes,
            },
        );
        assert_eq!(state.project, project);
        assert_eq!(
            state.document_name.as_deref(),
            Some("diagram.geodesic.lisp"),
        );
        assert!(state.message.contains("opened diagram.geodesic.lisp"));
    }

    #[test]
    fn invalid_document_bytes_keep_the_project_and_report_an_error() {
        let mut state = GuiState::default();
        let project = state.project.clone();
        apply_outcome(
            &mut state,
            FileOutcome::Opened {
                name: "broken.geodesic.lisp".to_owned(),
                bytes: vec![0xff, 0xfe],
            },
        );
        assert_eq!(state.project, project);
        assert_eq!(state.document_name, None);
        assert!(state.message.starts_with("error:"), "{}", state.message);
    }

    #[test]
    fn cancelled_outcome_leaves_the_document_and_message_untouched() {
        let mut state = GuiState {
            document_name: Some("diagram.geodesic.lisp".to_owned()),
            message: "ready".to_owned(),
            ..GuiState::default()
        };
        apply_outcome(
            &mut state,
            FileOutcome::Cancelled {
                kind: FileKind::Save,
            },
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
            FileOutcome::Failed {
                kind: FileKind::Export,
                message: "could not write diagram.svg".to_owned(),
            },
        );
        assert_eq!(state.message, "error: could not write diagram.svg");
    }

    #[test]
    fn save_and_export_outcomes_update_the_document_identity() {
        let mut state = GuiState::default();
        apply_outcome(
            &mut state,
            FileOutcome::Saved {
                name: "diagram.geodesic.lisp".to_owned(),
            },
        );
        assert_eq!(
            state.document_name.as_deref(),
            Some("diagram.geodesic.lisp"),
        );
        assert_eq!(state.message, "saved diagram.geodesic.lisp");

        apply_outcome(
            &mut state,
            FileOutcome::Exported {
                name: "diagram.svg".to_owned(),
            },
        );
        assert_eq!(state.message, "exported diagram.svg");
        assert_eq!(
            state.document_name.as_deref(),
            Some("diagram.geodesic.lisp"),
        );
    }
}
