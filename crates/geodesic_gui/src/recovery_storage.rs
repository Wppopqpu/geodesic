//! Atomic replacement of a recovery snapshot in one filesystem directory.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
/// Prevent a corrupt recovery file from allocating unbounded memory at startup.
const MAX_RECOVERY_BYTES: u64 = 64 * 1024 * 1024;

/// Per-session recovery files retain older and unreadable copies independently.
pub struct RecoveryStore {
    directory: PathBuf,
    legacy_current: PathBuf,
    legacy: PathBuf,
    selected: Mutex<Option<PathBuf>>,
    current: Mutex<Option<PathBuf>>,
}

impl RecoveryStore {
    /// Creates a store without changing existing recovery data.
    #[must_use]
    pub fn new(directory: PathBuf, legacy_current: PathBuf, legacy: PathBuf) -> Self {
        Self {
            directory,
            legacy_current,
            legacy,
            selected: Mutex::new(None),
            current: Mutex::new(None),
        }
    }

    fn generations(&self) -> Result<Vec<(u64, PathBuf)>, String> {
        let entries = match std::fs::read_dir(&self.directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(format!("could not list recovery directory: {error}")),
        };
        let mut generations = Vec::new();
        for entry in entries {
            let entry =
                entry.map_err(|error| format!("could not list recovery directory: {error}"))?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some(number) = name
                .strip_prefix("recovery-")
                .and_then(|name| name.strip_suffix(".json"))
                .map(str::parse::<u64>)
                .and_then(Result::ok)
            else {
                continue;
            };
            generations.push((number, entry.path()));
        }
        generations.sort_unstable_by_key(|entry| entry.0);
        Ok(generations)
    }

    /// Reads the latest undiscarded generation or the pre-migration copy.
    ///
    /// # Errors
    /// Returns an error without modifying any existing copy if reading fails.
    pub fn read(&self) -> Result<Option<Vec<u8>>, String> {
        let marker = self.directory.join("discarded");
        let cutoff = match std::fs::read_to_string(&marker) {
            Ok(value) => Some(
                value
                    .trim()
                    .parse::<u64>()
                    .map_err(|error| format!("invalid recovery discard marker: {error}"))?,
            ),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(format!("could not read recovery discard marker: {error}")),
        };
        let latest = self
            .generations()?
            .into_iter()
            .rev()
            .find(|(number, _)| cutoff.is_none_or(|cutoff| *number > cutoff))
            .map(|(_, path)| path);
        let path =
            match latest {
                Some(path) => Some(path),
                None if cutoff.is_none() => {
                    if self
                        .legacy_current
                        .try_exists()
                        .map_err(|error| format!("could not inspect recovery file: {error}"))?
                    {
                        Some(self.legacy_current.clone())
                    } else if self.legacy.try_exists().map_err(|error| {
                        format!("could not inspect legacy recovery file: {error}")
                    })? {
                        Some(self.legacy.clone())
                    } else {
                        None
                    }
                }
                None => None,
            };
        let Some(path) = path else { return Ok(None) };
        *self
            .selected
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(path.clone());
        read_recovery_path(&path)
            .map(Some)
            .map_err(|error| format!("could not read {}: {error}", path.display()))
    }

    /// Writes this session's snapshot without replacing another session's copy.
    ///
    /// # Errors
    /// Returns an error if allocation or atomic replacement fails.
    pub fn write(&self, contents: &[u8]) -> Result<(), String> {
        let mut current = self
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if current.is_none() {
            std::fs::create_dir_all(&self.directory).map_err(|error| error.to_string())?;
            let number = self
                .generations()?
                .last()
                .map_or(1, |(number, _)| number.saturating_add(1));
            *current = Some(reserve_generation(&self.directory, number)?);
        }
        write_recovery_atomically(
            current.as_deref().ok_or("recovery file unavailable")?,
            contents,
        )
    }

    /// Marks the offered copy and older copies discarded without deleting them.
    ///
    /// # Errors
    /// Returns an error if the discard marker cannot be committed.
    pub fn discard(&self) -> Result<(), String> {
        let selected = self
            .selected
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let path = selected.as_ref().ok_or("no recovery copy was offered")?;
        let cutoff = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix("recovery-"))
            .and_then(|name| name.strip_suffix(".json"))
            .map(str::parse::<u64>)
            .and_then(Result::ok)
            .unwrap_or(0);
        write_recovery_atomically(
            &self.directory.join("discarded"),
            cutoff.to_string().as_bytes(),
        )
    }
}

fn reserve_generation(directory: &Path, mut number: u64) -> Result<PathBuf, String> {
    loop {
        let path = directory.join(format!("recovery-{number}.json"));
        let claim = directory.join(format!("recovery-{number}.claim"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&claim)
        {
            Ok(_)
                if !path
                    .try_exists()
                    .map_err(|error| format!("could not inspect recovery file: {error}"))? =>
            {
                return Ok(path);
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("could not reserve recovery file: {error}")),
        }
        number = number
            .checked_add(1)
            .ok_or("recovery generation exhausted")?;
    }
}

/// Reads the current snapshot, falling back to the legacy copy only when absent.
///
/// # Errors
///
/// Returns an error for any read failure other than a missing file.
pub fn read_recovery_files(current: &Path, legacy: &Path) -> Result<Option<Vec<u8>>, String> {
    fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
        match read_recovery_path(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("could not read {}: {error}", path.display())),
        }
    }
    match read(current)? {
        Some(bytes) => Ok(Some(bytes)),
        None => read(legacy),
    }
}

fn read_recovery_path(path: &Path) -> std::io::Result<Vec<u8>> {
    let size = std::fs::metadata(path)?.len();
    if size > MAX_RECOVERY_BYTES {
        return Err(std::io::Error::other(format!(
            "recovery copy exceeds the {} MiB limit",
            MAX_RECOVERY_BYTES / (1024 * 1024),
        )));
    }
    std::fs::read(path)
}

/// Writes a complete recovery snapshot before atomically replacing the old one.
///
/// # Errors
///
/// Returns an error if the temporary file cannot be written, synced, or renamed.
/// The existing destination is untouched until the rename succeeds.
pub fn write_recovery_atomically(path: &Path, contents: &[u8]) -> Result<(), String> {
    write_with_hook(path, contents, || Ok(()))
}

fn write_with_hook(
    path: &Path,
    contents: &[u8],
    before_rename: impl FnOnce() -> std::io::Result<()>,
) -> Result<(), String> {
    let parent = path.parent().ok_or("recovery path has no parent")?;
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let name = path.file_name().ok_or("recovery path has no file name")?;
    let mut temporary = name.to_os_string();
    temporary.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed),
    ));
    let temporary = parent.join(temporary);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| format!("could not create recovery temporary file: {error}"))?;
    let result = (|| {
        file.write_all(contents)?;
        file.sync_all()?;
        before_rename()?;
        std::fs::rename(&temporary, path)?;
        #[cfg(unix)]
        std::fs::File::open(parent)?.sync_all()?;
        Ok::<_, std::io::Error>(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result.map_err(|error| format!("could not write recovery snapshot: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_keep_damaged_and_legacy_copies_while_discard_suppresses_fallback() {
        let directory = std::path::PathBuf::from("/tmp/opencode").join(format!(
            "geodesic-generations-{}-{}",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir(&directory).expect("scratch directory");
        let legacy = directory.join("old.lisp");
        let old_current = directory.join("old.json");
        std::fs::write(&legacy, b"legacy").expect("legacy");
        std::fs::write(&old_current, b"damaged").expect("damaged copy");
        let persistent = directory.join("persistent");
        let store = || RecoveryStore::new(persistent.clone(), old_current.clone(), legacy.clone());
        let first = store();
        assert_eq!(first.read().expect("read"), Some(b"damaged".to_vec()));
        first.write(b"new work").expect("new independent copy");
        assert_eq!(
            std::fs::read(&old_current).expect("damaged retained"),
            b"damaged",
        );
        let second = store();
        assert_eq!(second.read().expect("read"), Some(b"new work".to_vec()));
        second.discard().expect("discard");
        assert_eq!(store().read().expect("read"), None);
        assert_eq!(std::fs::read(&legacy).expect("legacy retained"), b"legacy");
        let third = store();
        third.write(b"later work").expect("later snapshot");
        assert_eq!(store().read().expect("read"), Some(b"later work".to_vec()));
        std::fs::remove_file(persistent.join("recovery-1.json")).expect("cleanup");
        std::fs::remove_file(persistent.join("recovery-2.json")).expect("cleanup");
        std::fs::remove_file(persistent.join("recovery-1.claim")).expect("cleanup");
        std::fs::remove_file(persistent.join("recovery-2.claim")).expect("cleanup");
        std::fs::remove_file(persistent.join("discarded")).expect("cleanup");
        std::fs::remove_dir(persistent).expect("cleanup");
        std::fs::remove_file(old_current).expect("cleanup");
        std::fs::remove_file(legacy).expect("cleanup");
        std::fs::remove_dir(directory).expect("cleanup");
    }

    #[test]
    fn interrupted_write_preserves_the_last_snapshot() {
        let directory = std::path::PathBuf::from("/tmp/opencode").join(format!(
            "geodesic-atomic-{}-{}",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir(&directory).expect("scratch directory");
        let path = directory.join("snapshot");
        std::fs::write(&path, b"previous").expect("previous snapshot");
        let result = write_with_hook(&path, b"next", || {
            Err(std::io::Error::other("simulated interruption"))
        });
        assert!(result.is_err());
        assert_eq!(
            std::fs::read(&path).expect("previous retained"),
            b"previous",
        );
        write_recovery_atomically(&path, b"next").expect("replacement");
        assert_eq!(std::fs::read(&path).expect("new snapshot"), b"next");
        std::fs::remove_file(path).expect("remove snapshot");
        std::fs::remove_dir(directory).expect("remove directory");
    }

    #[test]
    fn oversized_recovery_copy_is_rejected_before_reading() {
        let directory = std::path::PathBuf::from("/tmp/opencode").join(format!(
            "geodesic-recovery-limit-{}-{}",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir(&directory).expect("create directory");
        let current = directory.join("current");
        let legacy = directory.join("legacy");
        let file = std::fs::File::create(&current).expect("create current");
        file.set_len(MAX_RECOVERY_BYTES + 1)
            .expect("make oversized file");

        let error = read_recovery_files(&current, &legacy).expect_err("reject oversized copy");
        assert!(error.contains("64 MiB limit"), "{error}");

        std::fs::remove_file(current).expect("remove current");
        std::fs::remove_dir(directory).expect("remove directory");
    }
}
