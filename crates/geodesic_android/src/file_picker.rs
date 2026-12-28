//! Android Storage Access Framework backend for the GUI file service.
//!
//! Java owns content URIs and the document picker; only operation codes,
//! display names, and cache paths cross the JNI bridge. A picker result is
//! pushed onto a shared queue by the Java callback and resolved by the GUI
//! thread in [`FileBackend::poll`], so a large `.ggb` archive is never read on
//! the Java main thread.

use std::{
    collections::VecDeque,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use bevy::android::{ANDROID_APP, android_activity::AndroidApp};
use geodesic_gui::{
    ExportFormat, FileBackend, FileKind, FileLocation, FileOutcome, FileRequest, FileTarget,
};
use jni::{
    JValue, JavaVM,
    errors::ThrowRuntimeExAndDefault,
    jni_sig, jni_str,
    objects::{JObject, JString, Reference as _},
    sys::{jint, jlong, jobject},
};

/// File interaction codes shared with `MainActivity`.
///
/// Keep the discriminants in sync with the `OP_*` constants in
/// `android/app/src/main/java/org/geodesic/app/MainActivity.java`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum FileOperation {
    Open = 0,
    /// Write to the last project document without asking.
    Save = 1,
    /// Always ask for a project document.
    SaveAs = 2,
    /// Write to the last SVG document without asking.
    Export = 3,
    /// Always ask for an SVG document.
    ExportAs = 4,
    /// Write to the last project document, cancelling when there is none.
    SaveExisting = 5,
    /// Write to the last PNG document without asking.
    ExportPng = 6,
    /// Always ask for a PNG document.
    ExportPngAs = 7,
}

impl FileOperation {
    const fn code(self) -> jint {
        self as jint
    }

    const fn kind(self) -> FileKind {
        match self {
            Self::Open => FileKind::Open,
            Self::Save | Self::SaveAs | Self::SaveExisting => FileKind::Save,
            Self::Export | Self::ExportAs | Self::ExportPng | Self::ExportPngAs => FileKind::Export,
        }
    }

    fn from_code(code: jint) -> Option<Self> {
        match code {
            0 => Some(Self::Open),
            1 => Some(Self::Save),
            2 => Some(Self::SaveAs),
            3 => Some(Self::Export),
            4 => Some(Self::ExportAs),
            5 => Some(Self::SaveExisting),
            6 => Some(Self::ExportPng),
            7 => Some(Self::ExportPngAs),
            _ => None,
        }
    }
}

/// Result status shared with `MainActivity`.
///
/// Keep in sync with the `STATUS_*` constants in `MainActivity.java`.
const STATUS_OK: jint = 0;
const STATUS_CANCELLED: jint = 1;
const STATUS_FAILED: jint = 2;

/// One raw picker result from Java.
struct PendingPickerResult {
    request_id: u64,
    operation: jint,
    status: jint,
    /// Document name on success; an error message on failure.
    display_name: String,
    /// Opaque SAF URI on success.
    location: Option<String>,
    /// Cache file holding an opened document, or a staged document to write.
    cache_path: Option<String>,
}

static PENDING_RESULTS: OnceLock<Arc<Mutex<VecDeque<PendingPickerResult>>>> = OnceLock::new();

/// Distinguishes staged cache files within the process.
static NEXT_CACHE_FILE: AtomicU64 = AtomicU64::new(0);
static NEXT_REQUEST_ID: AtomicU64 = AtomicU64::new(1);

fn pending_results() -> Arc<Mutex<VecDeque<PendingPickerResult>>> {
    PENDING_RESULTS
        .get_or_init(|| Arc::new(Mutex::new(VecDeque::new())))
        .clone()
}

/// Storage Access Framework backend.
pub(crate) struct AndroidFileBackend {
    pending: Arc<Mutex<VecDeque<PendingPickerResult>>>,
    expected_request: Mutex<Option<u64>>,
    recovery: Option<geodesic_gui::RecoveryStore>,
}

impl AndroidFileBackend {
    pub(crate) fn new() -> Self {
        Self {
            pending: pending_results(),
            expected_request: Mutex::new(None),
            recovery: ANDROID_APP
                .get()
                .and_then(AndroidApp::internal_data_path)
                .and_then(|directory| {
                    let cache = cache_dir()?;
                    Some(geodesic_gui::RecoveryStore::new(
                        directory.join("recovery"),
                        cache.join(RECOVERY_FILE),
                        cache.join(LEGACY_RECOVERY_FILE),
                    ))
                }),
        }
    }
}

impl FileBackend for AndroidFileBackend {
    fn supports_recovery(&self) -> bool {
        true
    }

    fn start(&self, request: FileRequest) {
        let kind = request.kind();
        let request_id = NEXT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
        *lock(&self.expected_request) = Some(request_id);
        let Some(app) = ANDROID_APP.get() else {
            fail(
                &self.pending,
                kind,
                request_id,
                "the Android activity is not available".to_owned(),
            );
            return;
        };
        let app = app.clone();
        let prepared = match request {
            FileRequest::Open => Ok((FileOperation::Open, String::new(), None, None)),
            FileRequest::Save {
                suggested_name,
                contents,
                target,
            } => match target {
                FileTarget::Bound(FileLocation::Uri(location)) => {
                    stage_document(FileOperation::Save, suggested_name, &contents)
                        .map(|(operation, name, cache)| (operation, name, cache, Some(location)))
                }
                FileTarget::Bound(FileLocation::Path(_)) => {
                    Err("a desktop path cannot be written by the Android backend".to_owned())
                }
                FileTarget::Current | FileTarget::New => {
                    stage_document(FileOperation::SaveAs, suggested_name, &contents)
                        .map(|(operation, name, cache)| (operation, name, cache, None))
                }
            },
            FileRequest::SaveExisting {
                suggested_name,
                contents,
            } => stage_document(FileOperation::SaveExisting, suggested_name, &contents)
                .map(|(operation, name, cache)| (operation, name, cache, None)),
            FileRequest::Export {
                format,
                suggested_name,
                contents,
                target,
            } => match target {
                FileTarget::Bound(FileLocation::Uri(location)) => {
                    let operation = match format {
                        ExportFormat::Svg => FileOperation::Export,
                        ExportFormat::Png => FileOperation::ExportPng,
                    };
                    stage_document(operation, suggested_name, &contents)
                        .map(|(operation, name, cache)| (operation, name, cache, Some(location)))
                }
                FileTarget::Bound(FileLocation::Path(_)) => {
                    Err("a desktop path cannot be written by the Android backend".to_owned())
                }
                FileTarget::Current | FileTarget::New => {
                    let operation = match (format, target) {
                        (ExportFormat::Svg, FileTarget::Current) => FileOperation::Export,
                        (ExportFormat::Svg, FileTarget::New) => FileOperation::ExportAs,
                        (ExportFormat::Png, FileTarget::Current) => FileOperation::ExportPng,
                        (ExportFormat::Png, FileTarget::New) => FileOperation::ExportPngAs,
                        (_, FileTarget::Bound(_)) => unreachable!("bound target handled above"),
                    };
                    stage_document(operation, suggested_name, &contents)
                        .map(|(operation, name, cache)| (operation, name, cache, None))
                }
            },
        };
        let (operation, display_name, cache_path, location) = match prepared {
            Ok(prepared) => prepared,
            Err(message) => {
                fail(&self.pending, kind, request_id, message);
                return;
            }
        };
        let pending = Arc::clone(&self.pending);
        let picker_app = app.clone();
        app.run_on_java_main_thread(Box::new(move || {
            if let Err(message) = start_picker_on_java_thread(
                &picker_app,
                operation,
                request_id,
                &display_name,
                location.as_deref(),
                cache_path.as_deref(),
            ) {
                if let Some(path) = &cache_path {
                    let _ = fs::remove_file(path);
                }
                fail(&pending, operation.kind(), request_id, message);
            }
        }));
    }

    fn poll(&self) -> Option<FileOutcome> {
        loop {
            let pending = lock(&self.pending).pop_front()?;
            let expected = *lock(&self.expected_request);
            if expected == Some(pending.request_id) {
                *lock(&self.expected_request) = None;
                return Some(resolve(pending));
            }
            if let Some(path) = pending.cache_path {
                let _ = fs::remove_file(path);
            }
        }
    }

    fn read_recovery(&self) -> Result<Option<Vec<u8>>, String> {
        self.recovery
            .as_ref()
            .ok_or("the Android files directory is unavailable")?
            .read()
    }

    fn write_recovery(&self, contents: &[u8]) -> Result<(), String> {
        self.recovery
            .as_ref()
            .ok_or("the Android files directory is unavailable")?
            .write(contents)
    }

    fn recovery_isolated(&self) -> bool {
        true
    }

    fn discard_recovery(&self) -> Result<(), String> {
        self.recovery
            .as_ref()
            .ok_or("the Android files directory is unavailable")?
            .discard()
    }
}

/// Name of the recovery copy inside the application cache directory.
const RECOVERY_FILE: &str = "recovery.workspace.json";
const LEGACY_RECOVERY_FILE: &str = "recovery.geodesic.lisp";

/// Stages bytes for Java to copy into the picked document.
///
/// Only the cache path crosses JNI; the document contents stay in the file.
fn stage_document(
    operation: FileOperation,
    suggested_name: String,
    contents: &[u8],
) -> Result<(FileOperation, String, Option<String>), String> {
    let directory =
        cache_dir().ok_or_else(|| "the Android cache directory is unavailable".to_owned())?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("could not create {}: {error}", directory.display()))?;
    let extension = Path::new(&suggested_name)
        .extension()
        .and_then(OsStr::to_str)
        .unwrap_or("bin");
    let path = directory.join(format!(
        "geodesic-{}-{}.{extension}",
        std::process::id(),
        NEXT_CACHE_FILE.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&path, contents)
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;
    Ok((
        operation,
        suggested_name,
        Some(path.to_string_lossy().into_owned()),
    ))
}

/// `Context.getCacheDir()` is the `cache` sibling of the files directory that
/// `AndroidApp::internal_data_path` exposes.
fn cache_dir() -> Option<PathBuf> {
    let files = ANDROID_APP.get()?.internal_data_path()?;
    Some(match files.file_name().and_then(OsStr::to_str) {
        Some("files") => files.with_file_name("cache"),
        _ => files.join("cache"),
    })
}

/// Starts the Java picker from the Java main thread.
///
/// The activity reference is unowned: it stays valid while `app` lives, so it
/// is cast without taking ownership of the JNI global reference.
fn start_picker_on_java_thread(
    app: &AndroidApp,
    operation: FileOperation,
    request_id: u64,
    display_name: &str,
    location: Option<&str>,
    cache_path: Option<&str>,
) -> Result<(), String> {
    // SAFETY: `app` owns the JVM pointer for the process lifetime, and this
    // closure runs on the Java main thread, which is already attached.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        let activity_ptr = app.activity_as_ptr() as jobject;
        // SAFETY: `app` keeps the activity global reference alive, and the
        // returned cast does not take ownership of it.
        let activity = unsafe { env.as_cast_raw::<JObject>(&activity_ptr)? };
        let display_name = JString::from_str(env, display_name)?;
        let cache_path = cache_path
            .map(|path| JString::from_str(env, path))
            .transpose()?;
        let location = location
            .map(|location| JString::from_str(env, location))
            .transpose()?;
        let null = JObject::null();
        let location_argument = location
            .as_ref()
            .map_or(JValue::Object(&null), |location| JValue::Object(location));
        let cache_argument = cache_path
            .as_ref()
            .map_or(JValue::Object(&null), |path| JValue::Object(path));
        env.call_method(
            &activity,
            jni_str!("startFilePicker"),
            jni_sig!(
                (
                    requestId: jlong,
                    operation: jint,
                    displayName: JString,
                    location: JString,
                    cachePath: JString
                ) -> void
            ),
            &[
                JValue::Long(request_id as i64),
                JValue::Int(operation.code()),
                JValue::Object(&display_name),
                location_argument,
                cache_argument,
            ],
        )?;
        Ok(())
    })
    .map_err(|error| format!("could not start the Android file picker: {error}"))
}

/// Turns a raw Java result into the GUI outcome, reading opened bytes here.
fn resolve(pending: PendingPickerResult) -> FileOutcome {
    let Some(operation) = FileOperation::from_code(pending.operation) else {
        return FileOutcome::Failed {
            kind: FileKind::Save,
            message: format!("unknown file operation {}", pending.operation),
        };
    };
    let kind = operation.kind();
    match pending.status {
        STATUS_OK => match operation {
            FileOperation::Open => {
                let Some(path) = pending.cache_path else {
                    return FileOutcome::Failed {
                        kind,
                        message: "the picker returned no document".to_owned(),
                    };
                };
                let Some(location) = pending.location else {
                    let _ = fs::remove_file(&path);
                    return FileOutcome::Failed {
                        kind,
                        message: "the picker returned no document location".to_owned(),
                    };
                };
                let bytes = fs::read(&path);
                let _ = fs::remove_file(&path);
                match bytes {
                    Ok(bytes) => FileOutcome::Opened {
                        name: pending.display_name,
                        bytes,
                        location: FileLocation::Uri(location),
                    },
                    Err(error) => FileOutcome::Failed {
                        kind,
                        message: format!("could not read {path}: {error}"),
                    },
                }
            }
            FileOperation::Save | FileOperation::SaveAs | FileOperation::SaveExisting => {
                let Some(location) = pending.location else {
                    return FileOutcome::Failed {
                        kind,
                        message: "the picker returned no saved document location".to_owned(),
                    };
                };
                FileOutcome::Saved {
                    name: pending.display_name,
                    location: FileLocation::Uri(location),
                }
            }
            FileOperation::Export
            | FileOperation::ExportAs
            | FileOperation::ExportPng
            | FileOperation::ExportPngAs => FileOutcome::Exported {
                name: pending.display_name,
            },
        },
        STATUS_CANCELLED => FileOutcome::Cancelled { kind },
        _ => FileOutcome::Failed {
            kind,
            message: if pending.display_name.is_empty() {
                "the file picker failed".to_owned()
            } else {
                pending.display_name
            },
        },
    }
}

fn fail(
    pending: &Mutex<VecDeque<PendingPickerResult>>,
    kind: FileKind,
    request_id: u64,
    message: String,
) {
    lock(pending).push_back(PendingPickerResult {
        request_id,
        operation: match kind {
            FileKind::Open => FileOperation::Open,
            FileKind::Save => FileOperation::Save,
            FileKind::Export => FileOperation::Export,
        }
        .code(),
        status: STATUS_FAILED,
        display_name: message,
        location: None,
        cache_path: None,
    });
}

/// Receives one completed picker interaction from `MainActivity`.
///
/// The Java side passes the operation code, status, a document name (or error
/// message), and a cache path. The GUI thread polls the queue and applies the
/// outcome on its next frame.
#[unsafe(no_mangle)]
#[allow(
    unreachable_pub,
    reason = "The JVM resolves this symbol from MainActivity by name, not through the Rust module tree."
)]
pub extern "system" fn Java_org_geodesic_app_MainActivity_nativeFilePickerResult<'caller>(
    mut unowned_env: jni::EnvUnowned<'caller>,
    _class: jni::objects::JClass<'caller>,
    request_id: jlong,
    operation: jint,
    status: jint,
    display_name: JString<'caller>,
    location: JString<'caller>,
    cache_path: JString<'caller>,
) {
    let Some(request_id) = u64::try_from(request_id).ok() else {
        return;
    };
    let converted = unowned_env.with_env(
        |env| -> jni::errors::Result<Option<(String, Option<String>, Option<String>)>> {
            let display_name = if display_name.is_null() {
                String::new()
            } else {
                display_name.try_to_string(env)?
            };
            let cache_path = if cache_path.is_null() {
                None
            } else {
                Some(cache_path.try_to_string(env)?)
            };
            let location = if location.is_null() {
                None
            } else {
                Some(location.try_to_string(env)?)
            };
            Ok(Some((display_name, location, cache_path)))
        },
    );
    if let Some((display_name, location, cache_path)) =
        converted.resolve::<ThrowRuntimeExAndDefault>()
    {
        let pending = pending_results();
        lock(&pending).push_back(PendingPickerResult {
            request_id,
            operation,
            status,
            display_name,
            location,
            cache_path,
        });
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::{FileOperation, PendingPickerResult, STATUS_OK, resolve};
    use geodesic_gui::{FileLocation, FileOutcome};

    #[test]
    fn saved_uri_is_returned_as_an_opaque_location() {
        let outcome = resolve(PendingPickerResult {
            request_id: 1,
            operation: FileOperation::Save.code(),
            status: STATUS_OK,
            display_name: "diagram.geodesic.lisp".to_owned(),
            location: Some("content://provider/tree/opaque".to_owned()),
            cache_path: None,
        });
        assert_eq!(
            outcome,
            FileOutcome::Saved {
                name: "diagram.geodesic.lisp".to_owned(),
                location: FileLocation::Uri("content://provider/tree/opaque".to_owned()),
            }
        );
    }

    #[test]
    fn successful_save_without_a_uri_is_not_reported_as_saved() {
        let outcome = resolve(PendingPickerResult {
            request_id: 2,
            operation: FileOperation::Save.code(),
            status: STATUS_OK,
            display_name: "diagram.geodesic.lisp".to_owned(),
            location: None,
            cache_path: None,
        });
        assert_eq!(
            outcome,
            FileOutcome::Failed {
                kind: geodesic_gui::FileKind::Save,
                message: "the picker returned no saved document location".to_owned(),
            }
        );
    }
}
