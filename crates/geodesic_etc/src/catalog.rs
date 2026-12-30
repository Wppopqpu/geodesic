//! External ETC archive, lazy index loading, and a shard cache.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{Cursor, Read, Seek};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::Value;
use zip::ZipArchive;
use zip::result::ZipError;

use crate::center::{Center, CenterDetail, CenterKind};
use crate::error::EtcError;

/// Number of ETC ids grouped into one shard entry.
pub const SHARD_SIZE: u32 = 512;

/// ZIP entry holding the id-to-name-and-shard index.
pub const INDEX_ENTRY: &str = "index.json";

/// Shard number containing an ETC id.
#[must_use]
pub const fn shard_for_id(id: u32) -> u32 {
    id.saturating_sub(1) / SHARD_SIZE
}

/// ZIP entry name of one shard.
#[must_use]
pub fn shard_entry_name(shard: u32) -> String {
    format!("shard-{shard:06}.json")
}

const ARCHIVE_SCHEMA_VERSION: u64 = 1;
const SHARD_CACHE_CAPACITY: usize = 4;
const ARCHIVE_FILE_NAME: &str = "etc_centers.zip";

/// Reads named entries from an ETC archive.
trait EntrySource: Send + Sync {
    /// Returns `None` when the archive has no such entry.
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, EtcError>;
}

/// An archive stored in the external asset directory.
struct FileArchive {
    path: PathBuf,
}

impl FileArchive {
    fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl EntrySource for FileArchive {
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, EtcError> {
        let file = File::open(&self.path).map_err(|error| {
            EtcError::Archive(format!(
                "cannot open ETC archive {}: {error}",
                self.path.display(),
            ))
        })?;
        read_entry(
            ZipArchive::new(file).map_err(|error| {
                EtcError::Archive(format!(
                    "cannot open ETC archive {}: {error}",
                    self.path.display(),
                ))
            })?,
            name,
        )
    }
}

/// An archive supplied by an adapter that already loaded the external asset.
struct BytesArchive {
    bytes: Arc<[u8]>,
}

impl EntrySource for BytesArchive {
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, EtcError> {
        let archive = ZipArchive::new(Cursor::new(self.bytes.as_ref())).map_err(|error| {
            EtcError::Archive(format!("cannot open ETC archive from bytes: {error}"))
        })?;
        read_entry(archive, name)
    }
}

fn read_entry<R: Read + Seek>(
    mut archive: ZipArchive<R>,
    name: &str,
) -> Result<Option<Vec<u8>>, EtcError> {
    let mut entry = match archive.by_name(name) {
        Ok(entry) => entry,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(error) => {
            return Err(EtcError::Archive(format!(
                "cannot read archive entry {name:?}: {error}",
            )));
        }
    };
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes).map_err(|error| {
        EtcError::Archive(format!("cannot decompress archive entry {name:?}: {error}"))
    })?;
    Ok(Some(bytes))
}

fn default_archive_path() -> PathBuf {
    if let Ok(path) = std::env::var("GEODESIC_ETC_ARCHIVE") {
        return PathBuf::from(path);
    }
    let mut candidates = Vec::new();
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        candidates.push(directory.join("assets").join(ARCHIVE_FILE_NAME));
        if let Some(prefix) = directory.parent() {
            candidates.push(prefix.join("share/geodesic/assets").join(ARCHIVE_FILE_NAME));
        }
    }
    candidates.push(PathBuf::from("assets").join(ARCHIVE_FILE_NAME));
    candidates.push(PathBuf::from("../../assets").join(ARCHIVE_FILE_NAME));
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("assets").join(ARCHIVE_FILE_NAME))
}

struct IndexEntry {
    name: String,
    shard: u32,
}

/// The id index: a center name and its shard for every ETC id.
struct Index {
    entries: HashMap<u32, IndexEntry>,
}

impl Index {
    fn parse(bytes: &[u8]) -> Result<Self, EtcError> {
        let document: Value = serde_json::from_slice(bytes)
            .map_err(|error| EtcError::Archive(format!("index is not valid JSON: {error}")))?;
        check_schema(&document, "index")?;
        if let Some(shard_size) = document.get("shard_size").and_then(Value::as_u64)
            && shard_size != u64::from(SHARD_SIZE)
        {
            return Err(EtcError::Archive(format!(
                "index shard size {shard_size} does not match {SHARD_SIZE}",
            )));
        }
        let centers = document
            .get("centers")
            .and_then(Value::as_object)
            .ok_or_else(|| EtcError::Archive("index has no centers object".to_owned()))?;
        let mut entries = HashMap::with_capacity(centers.len());
        for (key, value) in centers {
            let id = parse_id(key, "index")?;
            let name = value
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| EtcError::Archive(format!("index entry X({id}) has no name")))?;
            let shard = value
                .get("shard")
                .and_then(Value::as_u64)
                .map(u32::try_from)
                .and_then(Result::ok)
                .ok_or_else(|| EtcError::Archive(format!("index entry X({id}) has no shard")))?;
            if shard != shard_for_id(id) {
                return Err(EtcError::Archive(format!(
                    "index entry X({id}) points at shard {shard}, expected {}",
                    shard_for_id(id),
                )));
            }
            entries.insert(
                id,
                IndexEntry {
                    name: name.to_owned(),
                    shard,
                },
            );
        }
        Ok(Self { entries })
    }
}

/// One decompressed shard: details keyed by ETC id.
struct Shard {
    centers: HashMap<u32, CenterDetail>,
}

impl Shard {
    fn parse(number: u32, bytes: &[u8]) -> Result<Self, EtcError> {
        let document: Value = serde_json::from_slice(bytes).map_err(|error| {
            EtcError::Archive(format!("shard {number} is not valid JSON: {error}"))
        })?;
        check_schema(&document, "shard")?;
        let centers = document
            .get("centers")
            .and_then(Value::as_object)
            .ok_or_else(|| EtcError::Archive(format!("shard {number} has no centers object")))?;
        let mut parsed = HashMap::with_capacity(centers.len());
        for (key, value) in centers {
            let id = parse_id(key, "shard")?;
            if shard_for_id(id) != number {
                return Err(EtcError::Archive(format!(
                    "X({id}) is stored in shard {number}, expected {}",
                    shard_for_id(id),
                )));
            }
            let kind = CenterKind::parse(
                value
                    .get("kind")
                    .and_then(Value::as_str)
                    .ok_or_else(|| EtcError::Archive(format!("X({id}) has no kind")))?,
            )?;
            let coordinates = value
                .get("coordinates")
                .and_then(Value::as_str)
                .ok_or_else(|| EtcError::Archive(format!("X({id}) has no coordinates")))?;
            let description = value
                .get("description")
                .and_then(Value::as_str)
                .map(str::to_owned);
            parsed.insert(
                id,
                CenterDetail {
                    kind,
                    coordinates: coordinates.to_owned(),
                    description,
                },
            );
        }
        Ok(Self { centers: parsed })
    }
}

fn check_schema(document: &Value, entry: &str) -> Result<(), EtcError> {
    let version = document.get("schema_version").and_then(Value::as_u64);
    if version != Some(ARCHIVE_SCHEMA_VERSION) {
        return Err(EtcError::Archive(format!(
            "{entry} schema version {version:?} is not {ARCHIVE_SCHEMA_VERSION}",
        )));
    }
    Ok(())
}

fn parse_id(key: &str, entry: &str) -> Result<u32, EtcError> {
    let id: u32 = key
        .parse()
        .map_err(|_| EtcError::Archive(format!("{entry} key {key:?} is not a center id")))?;
    if id == 0 {
        return Err(EtcError::Archive(format!(
            "{entry} contains the invalid center id 0",
        )));
    }
    Ok(id)
}

/// Small most-recently-used cache of decompressed shards.
#[derive(Default)]
struct ShardCache {
    entries: VecDeque<(u32, Arc<Shard>)>,
}

impl ShardCache {
    fn get(&mut self, number: u32) -> Option<Arc<Shard>> {
        let position = self
            .entries
            .iter()
            .position(|(cached, _)| *cached == number)?;
        let entry = self.entries.remove(position)?;
        let shard = Arc::clone(&entry.1);
        self.entries.push_front(entry);
        Some(shard)
    }

    fn insert(&mut self, number: u32, shard: Arc<Shard>) {
        if self.entries.len() >= SHARD_CACHE_CAPACITY {
            self.entries.pop_back();
        }
        self.entries.push_front((number, shard));
    }
}

/// External Encyclopedia of Triangle Centers data.
///
/// The index is read from the archive on first use, and each shard is
/// decompressed only when one of its centers is requested. A small
/// most-recently-used cache keeps recent shards available.
pub struct CenterCatalog {
    source: Box<dyn EntrySource>,
    index: OnceLock<Index>,
    cache: Mutex<ShardCache>,
}

impl CenterCatalog {
    /// Creates a catalog over the default external ETC archive.
    #[must_use]
    pub fn new() -> Self {
        Self::from_path(default_archive_path())
    }

    /// Creates a catalog over an archive file.
    #[must_use]
    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        Self {
            source: Box::new(FileArchive::new(path.into())),
            index: OnceLock::new(),
            cache: Mutex::new(ShardCache::default()),
        }
    }

    /// Creates a catalog over archive bytes supplied by an asset adapter.
    #[must_use]
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self {
            source: Box::new(BytesArchive {
                bytes: bytes.into(),
            }),
            index: OnceLock::new(),
            cache: Mutex::new(ShardCache::default()),
        }
    }

    #[cfg(test)]
    fn with_source(source: impl EntrySource + 'static) -> Self {
        Self {
            source: Box::new(source),
            index: OnceLock::new(),
            cache: Mutex::new(ShardCache::default()),
        }
    }

    /// Looks up the id and name of one center.
    ///
    /// # Errors
    /// Returns [`EtcError::UnknownCenter`] when the id is not in the index, or
    /// an archive error when the external data is malformed.
    pub fn center(&self, id: u32) -> Result<Center, EtcError> {
        let index = self.index()?;
        let entry = index.entries.get(&id).ok_or(EtcError::UnknownCenter(id))?;
        Ok(Center {
            id,
            name: entry.name.clone(),
        })
    }

    /// Returns center summaries in ascending id order without loading details.
    ///
    /// # Errors
    /// Returns an archive error when the external index is missing or malformed.
    pub fn centers(&self) -> Result<Vec<Center>, EtcError> {
        let index = self.index()?;
        let mut centers: Vec<_> = index
            .entries
            .iter()
            .map(|(&id, entry)| Center {
                id,
                name: entry.name.clone(),
            })
            .collect();
        centers.sort_unstable_by_key(|center| center.id);
        Ok(centers)
    }

    /// Looks up the formula and prose of one center, decompressing its shard if
    /// it is not cached.
    ///
    /// # Errors
    /// Returns [`EtcError::UnknownCenter`] when the id is not in the index, or
    /// an archive error when the shard is missing or malformed.
    pub fn detail(&self, id: u32) -> Result<CenterDetail, EtcError> {
        let shard_number = {
            let index = self.index()?;
            index
                .entries
                .get(&id)
                .ok_or(EtcError::UnknownCenter(id))?
                .shard
        };
        let shard = self.shard(id, shard_number)?;
        shard
            .centers
            .get(&id)
            .cloned()
            .ok_or(EtcError::CenterMissingFromShard {
                id,
                shard: shard_number,
            })
    }

    fn index(&self) -> Result<&Index, EtcError> {
        if let Some(index) = self.index.get() {
            return Ok(index);
        }
        let bytes = self
            .source
            .read(INDEX_ENTRY)?
            .ok_or_else(|| EtcError::Archive(format!("archive has no {INDEX_ENTRY:?}")))?;
        let index = Index::parse(&bytes)?;
        // A concurrent caller may have initialized the index first; both
        // values were parsed from the same archive bytes.
        let _ = self.index.set(index);
        self.index
            .get()
            .ok_or_else(|| EtcError::Archive("ETC index failed to initialize".to_owned()))
    }

    fn shard(&self, id: u32, number: u32) -> Result<Arc<Shard>, EtcError> {
        if let Some(shard) = self.cache().get(number) {
            return Ok(shard);
        }
        let name = shard_entry_name(number);
        let bytes = self
            .source
            .read(&name)?
            .ok_or(EtcError::MissingShard { id, shard: number })?;
        let shard = Arc::new(Shard::parse(number, &bytes)?);
        self.cache().insert(number, Arc::clone(&shard));
        Ok(shard)
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, ShardCache> {
        self.cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Default for CenterCatalog {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{CenterCatalog, EntrySource, FileArchive, INDEX_ENTRY, default_archive_path};
    use crate::error::EtcError;

    #[derive(Default)]
    struct Counters {
        reads: AtomicUsize,
        shard_reads: AtomicUsize,
    }

    struct CountingArchive {
        counters: Arc<Counters>,
    }

    impl EntrySource for CountingArchive {
        fn read(&self, name: &str) -> Result<Option<Vec<u8>>, EtcError> {
            self.counters.reads.fetch_add(1, Ordering::SeqCst);
            if name != INDEX_ENTRY {
                self.counters.shard_reads.fetch_add(1, Ordering::SeqCst);
            }
            FileArchive::new(default_archive_path()).read(name)
        }
    }

    fn catalog() -> (CenterCatalog, Arc<Counters>) {
        let counters = Arc::new(Counters::default());
        let catalog = CenterCatalog::with_source(CountingArchive {
            counters: Arc::clone(&counters),
        });
        (catalog, counters)
    }

    #[test]
    fn index_loads_without_touching_shards() {
        let (catalog, counters) = catalog();
        let center = catalog.center(1).expect("X(1)");
        assert_eq!(center.id, 1);
        assert_eq!(center.name, "INCENTER");
        assert_eq!(counters.reads.load(Ordering::SeqCst), 1);
        assert_eq!(counters.shard_reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn catalog_can_read_archive_bytes_from_an_asset_adapter() {
        let bytes = std::fs::read(default_archive_path()).expect("external ETC archive");
        let catalog = CenterCatalog::from_bytes(bytes);
        assert_eq!(catalog.center(1).expect("X(1)").name, "INCENTER");
    }

    #[test]
    fn listing_centers_is_sorted_and_does_not_load_shards() {
        let (catalog, counters) = catalog();
        let centers = catalog.centers().expect("center index");
        assert_eq!(centers.first().map(|center| center.id), Some(1));
        assert!(centers.windows(2).all(|pair| pair[0].id < pair[1].id));
        assert_eq!(counters.reads.load(Ordering::SeqCst), 1);
        assert_eq!(counters.shard_reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn shard_lookups_are_selective_and_cached() {
        let (catalog, counters) = catalog();
        catalog.detail(1).expect("X(1)");
        assert_eq!(counters.shard_reads.load(Ordering::SeqCst), 1);
        catalog.detail(2).expect("X(2)");
        assert_eq!(counters.shard_reads.load(Ordering::SeqCst), 1);
        catalog.detail(513).expect("X(513)");
        assert_eq!(counters.shard_reads.load(Ordering::SeqCst), 2);
        catalog.detail(1).expect("X(1) again");
        assert_eq!(counters.shard_reads.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn unknown_centers_do_not_read_shards() {
        let (catalog, counters) = catalog();
        assert!(matches!(
            catalog.detail(u32::MAX),
            Err(EtcError::UnknownCenter(u32::MAX))
        ));
        assert_eq!(counters.shard_reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn cache_evicts_least_recently_used_shard() {
        let (catalog, counters) = catalog();
        for id in [1, 513, 1028, 1570, 2051] {
            catalog.detail(id).expect("center");
        }
        assert_eq!(counters.shard_reads.load(Ordering::SeqCst), 5);
        catalog.detail(1).expect("evicted center");
        assert_eq!(counters.shard_reads.load(Ordering::SeqCst), 6);
        catalog.detail(2051).expect("cached center");
        assert_eq!(counters.shard_reads.load(Ordering::SeqCst), 6);
    }

    #[test]
    fn concurrent_first_use_is_safe() {
        let (catalog, _) = catalog();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    catalog.detail(1).expect("center");
                });
            }
        });
    }
}
