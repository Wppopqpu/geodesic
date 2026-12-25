//! Desktop file backend using native `rfd` dialogs.

use crate::document::{self, PROJECT_EXTENSION};
use crate::file_service::{
    ExportFormat, FileBackend, FileKind, FileLocation, FileOutcome, FileRequest, FileTarget,
};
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
    /// Last written path per image format.
    last_exports: Mutex<HashMap<ExportFormat, PathBuf>>,
}

impl FileBackend for DesktopFileBackend {
    fn start(&self, request: FileRequest) {
        let outcome = match request {
            FileRequest::Open => Self::open(),
            FileRequest::Save {
                suggested_name,
                contents,
                target,
            } => Self::save(&suggested_name, &contents, target),
            FileRequest::SaveExisting { .. } => FileOutcome::Cancelled {
                kind: FileKind::Save,
            },
            FileRequest::Export {
                format,
                suggested_name,
                contents,
                target,
            } => self.export(format, &suggested_name, &contents, &target),
        };
        lock(&self.outcomes).push_back(outcome);
    }

    fn poll(&self) -> Option<FileOutcome> {
        lock(&self.outcomes).pop_front()
    }
}

impl DesktopFileBackend {
    fn open() -> FileOutcome {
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
            Ok(bytes) => FileOutcome::Opened {
                name,
                bytes,
                location: FileLocation::Path(path),
            },
            Err(error) => FileOutcome::Failed {
                kind: FileKind::Open,
                message: format!("could not read {}: {error}", path.display()),
            },
        }
    }

    fn save(suggested_name: &str, contents: &[u8], target: FileTarget) -> FileOutcome {
        match target {
            FileTarget::Bound(FileLocation::Path(path)) => Self::write_save(&path, contents),
            FileTarget::Bound(FileLocation::Uri(_)) => FileOutcome::Failed {
                kind: FileKind::Save,
                message: "an Android URI cannot be written by the desktop backend".to_owned(),
            },
            FileTarget::Current | FileTarget::New => Self::save_with_picker(contents, || {
                rfd::FileDialog::new()
                    .add_filter("Geodesic project", &[PROJECT_EXTENSION])
                    .set_file_name(suggested_name)
                    .save_file()
            }),
        }
    }

    fn save_with_picker(contents: &[u8], picker: impl FnOnce() -> Option<PathBuf>) -> FileOutcome {
        let Some(selected) = picker() else {
            return FileOutcome::Cancelled {
                kind: FileKind::Save,
            };
        };
        let path = native_project_path(&selected);
        if path != selected && path.exists() {
            return FileOutcome::Failed {
                kind: FileKind::Save,
                message: format!("choose {} explicitly to overwrite it", path.display()),
            };
        }
        Self::write_save(&path, contents)
    }

    /// Writes project bytes to the path selected for this interaction.
    fn write_save(path: &Path, contents: &[u8]) -> FileOutcome {
        match fs::write(path, contents) {
            Ok(()) => {
                let name = display_name(path);
                FileOutcome::Saved {
                    name,
                    location: FileLocation::Path(path.to_owned()),
                }
            }
            Err(error) => FileOutcome::Failed {
                kind: FileKind::Save,
                message: format!("could not save {}: {error}", path.display()),
            },
        }
    }

    fn export(
        &self,
        format: ExportFormat,
        suggested_name: &str,
        contents: &[u8],
        target: &FileTarget,
    ) -> FileOutcome {
        self.export_with_picker(format, contents, target, || {
            let (label, extension) = match format {
                ExportFormat::Svg => ("Scalable Vector Graphics", "svg"),
                ExportFormat::Png => ("Portable Network Graphics", "png"),
            };
            rfd::FileDialog::new()
                .add_filter(label, &[extension])
                .set_file_name(suggested_name)
                .save_file()
        })
    }

    fn export_with_picker(
        &self,
        format: ExportFormat,
        contents: &[u8],
        target: &FileTarget,
        picker: impl FnOnce() -> Option<PathBuf>,
    ) -> FileOutcome {
        let existing = match target {
            FileTarget::Current => lock(&self.last_exports).get(&format).cloned(),
            FileTarget::New | FileTarget::Bound(_) => None,
        };
        let path = existing.or_else(picker);
        let Some(path) = path else {
            return FileOutcome::Cancelled {
                kind: FileKind::Export,
            };
        };
        self.write_export(format, &path, contents)
    }

    fn write_export(&self, format: ExportFormat, path: &Path, contents: &[u8]) -> FileOutcome {
        if format == ExportFormat::Png
            && !path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        {
            return FileOutcome::Failed {
                kind: FileKind::Export,
                message: "the PNG file name must end in .png".to_owned(),
            };
        }
        let other_format = match format {
            ExportFormat::Svg => ExportFormat::Png,
            ExportFormat::Png => ExportFormat::Svg,
        };
        if lock(&self.last_exports)
            .get(&other_format)
            .is_some_and(|other| other == path)
        {
            return FileOutcome::Failed {
                kind: FileKind::Export,
                message: "the selected location is already used by the other export format"
                    .to_owned(),
            };
        }
        match fs::write(path, contents) {
            Ok(()) => {
                lock(&self.last_exports).insert(format, path.to_owned());
                FileOutcome::Exported {
                    name: display_name(path),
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
    use super::{DesktopFileBackend, native_project_path};
    use crate::{
        ExportFormat, FileBackend, FileKind, FileLocation, FileOutcome, FileRequest, FileTarget,
    };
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

    #[test]
    fn same_named_files_cannot_be_overwritten_without_choosing_them() {
        let directory =
            PathBuf::from("/tmp/opencode").join(format!("geodesic-targets-{}", std::process::id()));
        std::fs::create_dir(&directory).expect("fresh directory");
        let first = directory.join("first.geodesic.lisp");
        let second = directory.join("second.geodesic.lisp");
        std::fs::create_dir(&first).expect("first directory");
        std::fs::create_dir(&second).expect("second directory");
        let first = first.join("same.geodesic.lisp");
        let second = second.join("same.geodesic.lisp");
        std::fs::write(&first, b"first").expect("first file");
        std::fs::write(&second, b"second").expect("second file");
        let backend = DesktopFileBackend::default();
        backend.start(FileRequest::SaveExisting {
            suggested_name: "same.geodesic.lisp".to_owned(),
            contents: b"wrong".to_vec(),
        });
        assert!(matches!(
            backend.poll(),
            Some(FileOutcome::Cancelled { .. })
        ));
        assert_eq!(std::fs::read(&first).expect("first retained"), b"first");
        assert_eq!(std::fs::read(&second).expect("second retained"), b"second");
        assert!(matches!(
            DesktopFileBackend::save_with_picker(b"selected", || Some(second.clone())),
            FileOutcome::Saved { .. }
        ));
        assert_eq!(std::fs::read(&first).expect("first retained"), b"first");
        assert_eq!(std::fs::read(&second).expect("second updated"), b"selected");
        assert!(matches!(
            DesktopFileBackend::save_with_picker(b"wrong", || Some(
                second.with_file_name("same.txt")
            )),
            FileOutcome::Failed { .. }
        ));
        assert_eq!(
            std::fs::read(&second).expect("second retained"),
            b"selected",
        );
        std::fs::remove_file(&first).expect("remove first");
        std::fs::remove_file(&second).expect("remove second");
        std::fs::remove_dir(first.parent().expect("first directory"))
            .expect("remove first directory");
        std::fs::remove_dir(second.parent().expect("second directory"))
            .expect("remove second directory");
        std::fs::remove_dir(directory).expect("remove directory");
    }

    #[test]
    fn bound_project_path_is_written_directly_without_normalizing_or_picking() {
        let directory =
            PathBuf::from("/tmp/opencode").join(format!("geodesic-bound-{}", std::process::id()));
        std::fs::create_dir(&directory).expect("fresh directory");
        let path = directory.join("bound.custom");
        assert!(matches!(
            DesktopFileBackend::save(
                "ignored.geodesic.lisp",
                b"bound",
                FileTarget::Bound(FileLocation::Path(path.clone())),
            ),
            FileOutcome::Saved { .. }
        ));
        assert_eq!(std::fs::read(&path).expect("bound file"), b"bound");
        std::fs::remove_file(path).expect("remove bound file");
        std::fs::remove_dir(directory).expect("remove bound directory");
    }

    #[test]
    fn export_paths_are_isolated_and_failed_writes_do_not_replace_them() {
        let directory =
            std::env::temp_dir().join(format!("geodesic-exports-{}", std::process::id()));
        std::fs::create_dir(&directory).expect("fresh test directory");
        let svg = directory.join("image.svg");
        let png = directory.join("image.png");
        let backend = DesktopFileBackend::default();
        assert!(matches!(
            backend.write_export(ExportFormat::Svg, &svg, b"svg"),
            FileOutcome::Exported { .. }
        ));
        assert!(matches!(
            backend.write_export(ExportFormat::Png, &png, b"png"),
            FileOutcome::Exported { .. }
        ));
        assert!(matches!(
            backend.write_export(ExportFormat::Png, &svg, b"wrong"),
            FileOutcome::Failed {
                kind: FileKind::Export,
                ..
            }
        ));
        assert!(matches!(
            backend.write_export(
                ExportFormat::Png,
                &directory.join("missing/image.png"),
                b"wrong"
            ),
            FileOutcome::Failed {
                kind: FileKind::Export,
                ..
            }
        ));
        backend.start(FileRequest::Export {
            format: ExportFormat::Png,
            suggested_name: "ignored.png".to_owned(),
            contents: b"new png".to_vec(),
            target: FileTarget::Current,
        });
        assert!(matches!(backend.poll(), Some(FileOutcome::Exported { .. })));
        assert_eq!(std::fs::read(&svg).expect("svg"), b"svg");
        assert_eq!(std::fs::read(&png).expect("png"), b"new png");
        let png_as = check_export_as(&backend, &directory, &png);
        std::fs::remove_file(svg).expect("remove test svg");
        std::fs::remove_file(png).expect("remove test png");
        std::fs::remove_file(png_as).expect("remove test png");
        std::fs::remove_dir(directory).expect("remove test directory");
    }

    fn check_export_as(
        backend: &DesktopFileBackend,
        directory: &std::path::Path,
        png: &std::path::Path,
    ) -> PathBuf {
        assert!(matches!(
            backend.export_with_picker(ExportFormat::Png, b"cancelled", &FileTarget::New, || None),
            FileOutcome::Cancelled {
                kind: FileKind::Export
            }
        ));
        let png_as = directory.join("other.png");
        assert!(matches!(
            backend.export_with_picker(ExportFormat::Png, b"as", &FileTarget::New, || Some(
                png_as.clone()
            )),
            FileOutcome::Exported { .. }
        ));
        assert!(matches!(
            backend.export_with_picker(
                ExportFormat::Png,
                b"reuse",
                &FileTarget::Current,
                || panic!("must reuse PNG")
            ),
            FileOutcome::Exported { .. }
        ));
        assert_eq!(std::fs::read(png).expect("original PNG"), b"new png");
        assert_eq!(std::fs::read(&png_as).expect("new PNG"), b"reuse");
        assert!(matches!(
            backend.write_export(ExportFormat::Svg, &png_as, b"wrong"),
            FileOutcome::Failed {
                kind: FileKind::Export,
                ..
            }
        ));
        png_as
    }
}
