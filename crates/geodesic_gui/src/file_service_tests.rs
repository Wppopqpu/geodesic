use super::{
    CloseChoice, FileBackend, FileCompletion, FileKind, FileLocation, FileOutcome, FileRequest,
    FileService, FileTarget, apply_close_choice, apply_outcome, lock, request_close, save_all,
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

fn test_location(name: &str) -> FileLocation {
    FileLocation::Path(name.into())
}

fn service() -> (FileService, FakeFileBackend) {
    let backend = FakeFileBackend::default();
    (FileService::new(Box::new(backend.clone())), backend)
}

#[test]
fn image_exports_route_same_view_at_double_scale_and_handle_cancellation() {
    let (mut files, backend) = service();
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 6 (point A 0 0) (point B 4 3))").expect("project"),
    );
    let view = crate::geodesic_presentation::ViewSpec {
        center_x: 100.0,
        center_y: -50.0,
        half_width: 1.0,
        half_height: 2.0,
        world_per_pixel: 0.5,
        ..Default::default()
    };
    super::export_document(
        &mut state,
        &mut files,
        &view,
        super::ExportFormat::Svg,
        FileTarget::New,
    );
    let svg = match &backend.requests()[0] {
        FileRequest::Export {
            format: super::ExportFormat::Svg,
            suggested_name,
            contents,
            target: FileTarget::New,
        } => {
            assert_eq!(suggested_name, "untitled.svg");
            String::from_utf8(contents.clone()).expect("SVG text")
        }
        other => panic!("unexpected request: {other:?}"),
    };
    backend.complete(FileOutcome::Cancelled {
        kind: FileKind::Export,
    });
    apply_outcome(&mut state, files.poll().expect("cancelled"));
    super::export_document(
        &mut state,
        &mut files,
        &view,
        super::ExportFormat::Png,
        FileTarget::Current,
    );
    assert_png_request(&backend.requests()[1], &svg);
    backend.complete(FileOutcome::Failed {
        kind: FileKind::Export,
        message: "permission denied".to_owned(),
    });
    apply_outcome(&mut state, files.poll().expect("failed"));
    assert_eq!(state.message, "error: permission denied");
}

#[test]
fn cancelled_save_as_can_be_started_again_and_failed_save_keeps_document_dirty() {
    let (mut files, backend) = service();
    let (mut state, document) = dirty_document();

    assert!(super::save_document(&mut state, &mut files, document, true));
    backend.complete(FileOutcome::Cancelled {
        kind: FileKind::Save,
    });
    apply_outcome(&mut state, files.poll().expect("cancelled save"));
    assert!(!files.is_busy());
    assert!(
        state
            .workspace
            .document(document)
            .expect("document")
            .is_dirty(),
    );

    assert!(super::save_document(&mut state, &mut files, document, true));
    backend.complete(FileOutcome::Failed {
        kind: FileKind::Save,
        message: "provider write failed".to_owned(),
    });
    apply_outcome(&mut state, files.poll().expect("failed save"));
    assert!(!files.is_busy());
    assert!(
        state
            .workspace
            .document(document)
            .expect("document")
            .is_dirty(),
    );
    assert_eq!(backend.requests().len(), 2);
    assert_eq!(state.message, "error: provider write failed");
}

fn assert_png_request(request: &FileRequest, svg: &str) {
    match request {
        FileRequest::Export {
            format: super::ExportFormat::Png,
            suggested_name,
            contents,
            target: FileTarget::Current,
        } => {
            assert_eq!(suggested_name, "untitled.png");
            assert_eq!(&contents[..8], b"\x89PNG\r\n\x1a\n");
            let dimension = |start| {
                u32::from_be_bytes(contents[start..start + 4].try_into().expect("dimension"))
            };
            let root = svg.split('>').next().expect("root");
            let svg_dimension = |name: &str| -> f64 {
                root.split(&format!(r#"{name}=""#))
                    .nth(1)
                    .expect("attribute")
                    .split('"')
                    .next()
                    .expect("value")
                    .parse()
                    .expect("number")
            };
            assert_eq!(
                f64::from(dimension(16)),
                (svg_dimension("width") * 2.0).round(),
            );
            assert_eq!(
                f64::from(dimension(20)),
                (svg_dimension("height") * 2.0).round(),
            );
            assert_eq!((dimension(16), dimension(20)), (464, 364));
        }
        other => panic!("unexpected request: {other:?}"),
    }
}

#[test]
fn oversized_png_reports_limit_without_starting_picker() {
    let (mut files, backend) = service();
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 6 (point A -100 -100) (point B 100 100))")
            .expect("project"),
    );
    super::export_document(
        &mut state,
        &mut files,
        &crate::geodesic_presentation::ViewSpec::default(),
        super::ExportFormat::Png,
        FileTarget::New,
    );
    assert!(state.message.contains("pixel limit"), "{}", state.message);
    assert_eq!(backend.requests(), Vec::<FileRequest>::new());
}

/// A completion for a request made for one document.
fn completion(document: Option<DocumentId>, outcome: FileOutcome) -> FileCompletion {
    FileCompletion {
        document,
        revision: None,
        outcome,
    }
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
            target: FileTarget::New,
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
        location: test_location(name),
    });
    let outcome = files.poll().expect("save outcome");
    let document = outcome.document.expect("save has a document");
    apply_outcome(state, outcome);
    files.start_queued_save();
    document
}

#[test]
fn queued_save_completion_tracks_the_written_revision_even_when_next_save_fails() {
    let (mut files, backend) = service();
    let (mut state, id) = dirty_document();
    assert!(super::save_document(&mut state, &mut files, id, false));
    state.sync_lisp_draft();
    assert!(super::save_document(&mut state, &mut files, id, false));
    complete_save(&mut state, &mut files, &backend, "first.lisp");
    assert!(
        state.is_dirty(),
        "first save must not persist the queued revision",
    );
    backend.complete(FileOutcome::Failed {
        kind: FileKind::Save,
        message: "write failed".to_owned(),
    });
    apply_outcome(&mut state, files.poll().expect("failed save"));
    assert!(
        state.is_dirty(),
        "failed queued save must leave newer edits dirty",
    );
}

#[test]
fn close_after_save_keeps_a_draft_edited_during_the_picker() {
    let (mut files, backend) = service();
    let (mut state, id) = dirty_document();
    request_close(&mut state, id);
    apply_close_choice(&mut state, &mut files, id, CloseChoice::Save);
    state.lisp_draft.source = "(incomplete".to_owned();
    state.edit_lisp_draft(1.0);
    complete_save(&mut state, &mut files, &backend, "saved.lisp");
    let document = state.workspace.document(id).expect("draft remains open");
    assert_eq!(document.lisp_draft.source, "(incomplete");
    assert!(!document.project_is_editable());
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
        super::ExportFormat::Svg,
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
        location: test_location("first.geodesic.lisp"),
    });
    assert_eq!(
        service.poll(),
        Some(completion(
            Some(document),
            FileOutcome::Saved {
                name: "first.geodesic.lisp".to_owned(),
                location: test_location("first.geodesic.lisp")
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
        location: test_location("first.geodesic.lisp"),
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
        location: test_location("first.geodesic.lisp"),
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
        location: test_location("first.geodesic.lisp"),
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
fn ordinary_save_reuses_the_document_bound_location() {
    let (mut files, backend) = service();
    let (mut state, id) = dirty_document();
    let location = test_location("/tmp/opencode/diagram.geodesic.lisp");
    state
        .workspace
        .document_mut(id)
        .expect("document")
        .file_location = Some(location.clone());

    assert!(super::save_document(&mut state, &mut files, id, false));
    assert!(matches!(
        backend.requests().as_slice(),
        [FileRequest::Save {
            target: FileTarget::Bound(requested),
            ..
        }] if requested == &location
    ));

    backend.complete(FileOutcome::Saved {
        name: "diagram.geodesic.lisp".to_owned(),
        location: location.clone(),
    });
    apply_outcome(&mut state, files.poll().expect("save outcome"));
    assert_eq!(
        state
            .workspace
            .document(id)
            .expect("document")
            .file_location,
        Some(location),
    );
    assert!(!state.workspace.document(id).expect("document").is_dirty());
}

#[test]
fn save_as_forces_new_picker_even_when_a_document_has_a_location() {
    let (mut files, backend) = service();
    let (mut state, id) = dirty_document();
    state
        .workspace
        .document_mut(id)
        .expect("document")
        .file_location = Some(test_location("/tmp/opencode/original.geodesic.lisp"));

    assert!(super::save_document(&mut state, &mut files, id, true));
    assert!(matches!(
        backend.requests().as_slice(),
        [FileRequest::Save {
            target: FileTarget::New,
            ..
        }]
    ));
}

#[test]
fn failed_save_keeps_the_previous_document_location() {
    let (mut files, backend) = service();
    let (mut state, id) = dirty_document();
    let old = test_location("/tmp/opencode/original.geodesic.lisp");
    state
        .workspace
        .document_mut(id)
        .expect("document")
        .file_location = Some(old.clone());

    assert!(super::save_document(&mut state, &mut files, id, false));
    backend.complete(FileOutcome::Failed {
        kind: FileKind::Save,
        message: "permission denied".to_owned(),
    });
    apply_outcome(&mut state, files.poll().expect("failed save"));
    assert_eq!(
        state
            .workspace
            .document(id)
            .expect("document")
            .file_location,
        Some(old),
    );
}

#[test]
fn bound_uri_and_desktop_path_save_without_opening_a_picker() {
    let (mut state, id) = dirty_document();
    let uri = "content://provider/document/42".to_owned();
    state
        .workspace
        .document_mut(id)
        .expect("document")
        .file_location = Some(FileLocation::Uri(uri.clone()));
    let (mut files, backend) = service();
    assert!(super::save_document(&mut state, &mut files, id, false));
    assert!(matches!(
        backend.requests().as_slice(),
        [FileRequest::Save {
            target: FileTarget::Bound(FileLocation::Uri(location)),
            ..
        }] if location == &uri
    ));

    let directory = std::path::PathBuf::from("/tmp/opencode")
        .join(format!("geodesic-service-bound-{}", std::process::id()));
    std::fs::create_dir(&directory).expect("scratch directory");
    let path = directory.join("recovered.geodesic.lisp");
    let expected =
        crate::geodesic_io::save(&state.workspace.document(id).expect("document").project)
            .expect("project serializes");
    state
        .workspace
        .document_mut(id)
        .expect("document")
        .file_location = Some(FileLocation::Path(path.clone()));
    let mut desktop_files =
        FileService::new(Box::new(crate::file_desktop::DesktopFileBackend::default()));
    assert!(super::save_document(
        &mut state,
        &mut desktop_files,
        id,
        false
    ));
    let completion = desktop_files
        .poll()
        .expect("desktop save completes without picker");
    assert!(matches!(completion.outcome, FileOutcome::Saved { .. }));
    apply_outcome(&mut state, completion);
    assert_eq!(
        std::fs::read(&path).expect("bound file"),
        expected.as_bytes(),
    );
    assert!(!state.workspace.document(id).expect("document").is_dirty());
    std::fs::remove_file(path).expect("remove bound file");
    std::fs::remove_dir(directory).expect("remove scratch directory");
}

#[test]
fn same_named_documents_keep_distinct_bound_locations() {
    let (mut state, first, second) = two_documents();
    let first_location = test_location("/tmp/opencode/first/same.geodesic.lisp");
    let second_location = test_location("/tmp/opencode/second/same.geodesic.lisp");
    for (id, location) in [
        (first, first_location.clone()),
        (second, second_location.clone()),
    ] {
        let document = state.workspace.document_mut(id).expect("document");
        document.document_name = Some("same.geodesic.lisp".to_owned());
        document.file_location = Some(location);
        document.sync_lisp_draft();
    }
    let (mut files, backend) = service();
    assert_eq!(save_all(&mut state, &mut files), 2);
    assert!(matches!(
        &backend.requests()[0],
        FileRequest::Save {
            target: FileTarget::Bound(location),
            ..
        } if location == &first_location
    ));
    backend.complete(FileOutcome::Saved {
        name: "same.geodesic.lisp".to_owned(),
        location: first_location,
    });
    apply_outcome(&mut state, files.poll().expect("first save"));
    files.start_queued_save();
    assert!(matches!(
        &backend.requests()[1],
        FileRequest::Save {
            target: FileTarget::Bound(location),
            ..
        } if location == &second_location
    ));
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
                location: test_location("diagram.geodesic.lisp"),
            },
        ),
    );
    assert_eq!(state.workspace.active_id(), start);
    assert_eq!(state.project, project);
    assert_eq!(
        state.document_name.as_deref(),
        Some("diagram.geodesic.lisp"),
    );
    assert_eq!(
        state.workspace.active().file_location,
        Some(test_location("diagram.geodesic.lisp")),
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
                    location: test_location("legacy.geodesic.lisp"),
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
                location: test_location("first.geodesic.lisp"),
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
                location: test_location("second.geodesic.lisp"),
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
                location: test_location("broken.geodesic.lisp"),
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
                location: test_location("diagram.geodesic.lisp"),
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
fn same_named_documents_always_choose_their_own_save_target() {
    let (mut state, first, second) = two_documents();
    for id in [first, second] {
        let document = state.workspace.document_mut(id).expect("document");
        document.document_name = Some("same.geodesic.lisp".to_owned());
        document.sync_lisp_draft();
    }
    let (mut files, backend) = service();
    assert_eq!(save_all(&mut state, &mut files), 2);
    assert_save_request(
        &backend.requests()[0],
        "same.geodesic.lisp",
        &state.workspace.document(first).expect("first").project,
    );
    assert_eq!(
        complete_save(&mut state, &mut files, &backend, "same.geodesic.lisp"),
        first,
    );
    assert_save_request(
        &backend.requests()[1],
        "same.geodesic.lisp",
        &state.workspace.document(second).expect("second").project,
    );
}

#[test]
fn pending_lisp_draft_cannot_be_silently_saved_or_closed() {
    let mut state = GuiState::default();
    let id = state.workspace.active_id();
    state.lisp_draft.source = "(incomplete".to_owned();
    state.edit_lisp_draft(1.0);
    let (mut files, backend) = service();
    assert!(!super::save_document(&mut state, &mut files, id, false));
    assert_eq!(backend.requests(), Vec::<FileRequest>::new());
    assert!(state.workspace.has_dirty());
    assert_eq!(save_all(&mut state, &mut files), 0);
    request_close(&mut state, id);
    assert_eq!(state.close_prompt, Some(id));
    assert_eq!(state.lisp_draft.source, "(incomplete");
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
        location: test_location("untitled.geodesic.lisp"),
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
