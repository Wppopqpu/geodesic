//! Desktop file backend using native `rfd` dialogs.

use crate::document::{self, PROJECT_EXTENSION};
use crate::file_service::{FileBackend, FileKind, FileOutcome, FileRequest, FileTarget};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Native desktop dialogs.
///
/// `rfd` is synchronous, so [`FileBackend::start`] blocks while a dialog is
/// open and queues the outcome for the next [`FileBackend::poll`]. The Bevy loop
/// resumes as soon as the user answers, as it did with direct dialog calls.
#[derive(Default)]
pub(crate) struct DesktopFileBackend {
    outcomes: Mutex<VecDeque<FileOutcome>>,
    /// Last written path per project display name, reused by a plain Save.
    ///
    /// A document's display name is the GUI's identity for it; the platform
    /// path behind that identity stays in this adapter.
    saves: Mutex<HashMap<String, PathBuf>>,
    /// Last SVG document, reused by an export that allows it.
    last_export: Mutex<Option<PathBuf>>,
}

impl FileBackend for DesktopFileBackend {
    fn start(&self, request: FileRequest) {
        let outcome = match request {
            FileRequest::Open => self.open(),
            FileRequest::Save {
                suggested_name,
                contents,
                target,
            } => self.save(&suggested_name, &contents, target),
            FileRequest::SaveExisting {
                suggested_name,
                contents,
            } => match lock(&self.saves).get(&suggested_name).cloned() {
                Some(path) => self.write_save(&path, &contents),
                None => FileOutcome::Cancelled {
                    kind: FileKind::Save,
                },
            },
            FileRequest::Export {
                suggested_name,
                contents,
                target,
            } => self.export(&suggested_name, &contents, target),
        };
        lock(&self.outcomes).push_back(outcome);
    }

    fn poll(&self) -> Option<FileOutcome> {
        lock(&self.outcomes).pop_front()
    }
}

impl DesktopFileBackend {
    fn open(&self) -> FileOutcome {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Geodesic project", &[PROJECT_EXTENSION])
            .add_filter("GeoGebra archive", &["ggb"])
            .pick_file()
        else {
            return FileOutcome::Cancelled {
                kind: FileKind::Open,
            };
        };
        let name = display_name(&path);
        match fs::read(&path) {
            Ok(bytes) => {
                // A .ggb archive is an import source, not a project document
                // that a later Save may overwrite.
                if document::is_project_name(&name) {
                    lock(&self.saves).insert(name.clone(), path);
                }
                FileOutcome::Opened { name, bytes }
            }
            Err(error) => FileOutcome::Failed {
                kind: FileKind::Open,
                message: format!("could not read {}: {error}", path.display()),
            },
        }
    }

    fn save(&self, suggested_name: &str, contents: &[u8], target: FileTarget) -> FileOutcome {
        let existing = match target {
            FileTarget::Current => lock(&self.saves).get(suggested_name).cloned(),
            FileTarget::New => None,
        };
        let path = existing.or_else(|| {
            rfd::FileDialog::new()
                .add_filter("Geodesic project", &[PROJECT_EXTENSION])
                .set_file_name(suggested_name)
                .save_file()
                .map(|path| native_project_path(&path))
        });
        let Some(path) = path else {
            return FileOutcome::Cancelled {
                kind: FileKind::Save,
            };
        };
        self.write_save(&path, contents)
    }

    /// Writes project bytes to a known path and remembers it for later saves.
    fn write_save(&self, path: &Path, contents: &[u8]) -> FileOutcome {
        match fs::write(path, contents) {
            Ok(()) => {
                let name = display_name(path);
                lock(&self.saves).insert(name.clone(), path.to_owned());
                FileOutcome::Saved { name }
            }
            Err(error) => FileOutcome::Failed {
                kind: FileKind::Save,
                message: format!("could not save {}: {error}", path.display()),
            },
        }
    }

    fn export(&self, suggested_name: &str, contents: &[u8], target: FileTarget) -> FileOutcome {
        let existing = match target {
            FileTarget::Current => lock(&self.last_export).clone(),
            FileTarget::New => None,
        };
        let path = existing.or_else(|| {
            rfd::FileDialog::new()
                .add_filter("Scalable Vector Graphics", &["svg"])
                .set_file_name(suggested_name)
                .save_file()
        });
        let Some(path) = path else {
            return FileOutcome::Cancelled {
                kind: FileKind::Export,
            };
        };
        match fs::write(&path, contents) {
            Ok(()) => {
                *lock(&self.last_export) = Some(path.clone());
                FileOutcome::Exported {
                    name: display_name(&path),
                }
            }
            Err(error) => FileOutcome::Failed {
                kind: FileKind::Export,
                message: format!("could not write {}: {error}", path.display()),
            },
        }
    }
}

/// Ensures a desktop save path ends with the compound project extension.
fn native_project_path(path: &Path) -> PathBuf {
    let has_project_suffix = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(document::is_project_name);
    if has_project_suffix {
        path.to_owned()
    } else {
        path.with_extension(PROJECT_EXTENSION)
    }
}

/// Human-readable document name without its directory.
fn display_name(path: &Path) -> String {
    match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => path.display().to_string(),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::native_project_path;
    use std::path::PathBuf;

    #[test]
    fn native_projects_use_the_compound_lisp_extension() {
        assert_eq!(
            native_project_path(&PathBuf::from("diagram")),
            PathBuf::from("diagram.geodesic.lisp"),
        );
        assert_eq!(
            native_project_path(&PathBuf::from("diagram.geodesic.lisp")),
            PathBuf::from("diagram.geodesic.lisp"),
        );
        assert_eq!(
            native_project_path(&PathBuf::from("diagram.lisp")),
            PathBuf::from("diagram.geodesic.lisp"),
        );
        assert_eq!(
            native_project_path(&PathBuf::from("diagram.txt")),
            PathBuf::from("diagram.geodesic.lisp"),
        );
    }
}
