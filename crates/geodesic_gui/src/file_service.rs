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
            Self::Save { .. } => FileKind::Save,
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
}

/// Bevy resource owning the backend and the one in-flight request.
#[derive(Resource)]
pub(crate) struct FileService {
    backend: Box<dyn FileBackend>,
    pending: Option<FileKind>,
}

impl FileService {
    pub(crate) fn new(backend: Box<dyn FileBackend>) -> Self {
        Self {
            backend,
            pending: None,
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
    pub(crate) fn request_save(
        &mut self,
        suggested_name: String,
        contents: Vec<u8>,
        target: FileTarget,
    ) -> bool {
        self.request(FileRequest::Save {
            suggested_name,
            contents,
            target,
        })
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
                state.document_name = Some(name);
                state.message = message;
            }
            Err(error) => state.message = format!("error: {error}"),
        },
        FileOutcome::Saved { name } => {
            state.message = format!("saved {name}");
            state.document_name = Some(name);
        }
        FileOutcome::Exported { name } => state.message = format!("exported {name}"),
        FileOutcome::Cancelled { .. } => {}
        FileOutcome::Failed { message, .. } => state.message = format!("error: {message}"),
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
