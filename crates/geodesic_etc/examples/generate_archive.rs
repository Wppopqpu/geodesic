//! Regenerates the external ETC archive from a compiled center JSON file.
//!
//! ```text
//! cargo run -p geodesic_etc --example generate_archive -- <input.json> <output.zip>
//! ```
//!
//! The input is the compiled ETC center document:
//!
//! ```json
//! {
//!   "source": "Encyclopedia of Triangle Centers, Clark Kimberling, ...",
//!   "schema_version": 1,
//!   "centers": [
//!     {
//!       "id": 1,
//!       "name": "INCENTER",
//!       "kind": "barycentric",
//!       "coordinates": "a : b : c",
//!       "description": "optional prose"
//!     }
//!   ]
//! }
//! ```
//!
//! Centers are grouped into 512-id shards. `index.json` holds the id, name,
//! and shard; each `shard-NNNNNN.json` holds the kind, coordinates, and
//! description. Entry order and timestamps are fixed so the archive is
//! reproducible.

use geodesic_etc::{INDEX_ENTRY, SHARD_SIZE, shard_entry_name, shard_for_id};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::error::Error;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::{env, fs};
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

const SCHEMA_VERSION: u64 = 1;
const SOURCE: &str = "Encyclopedia of Triangle Centers, Clark Kimberling, https://faculty.evansville.edu/ck6/encyclopedia/etc.html";
const USAGE: &str =
    "usage: cargo run -p geodesic_etc --example generate_archive -- <input.json> <output.zip>";

type CenterIndex = BTreeMap<u32, (String, u32)>;
type Shards = BTreeMap<u32, Vec<Record>>;

struct Record {
    id: u32,
    kind: String,
    coordinates: String,
    description: Option<String>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let (input, output) = arguments()?;
    let (index, shards) = read_centers(&input)?;
    let center_count = index.len();
    let shard_count = shards.len();

    write_archive(&output, index, shards)?;
    eprintln!(
        "wrote {shard_count} shards for {center_count} centers to {}",
        output.to_string_lossy(),
    );
    Ok(())
}

fn arguments() -> Result<(PathBuf, PathBuf), Box<dyn Error>> {
    let mut arguments = env::args_os().skip(1);
    let input = arguments.next().ok_or(USAGE)?;
    let output = arguments.next().ok_or(USAGE)?;
    if arguments.next().is_some() {
        return Err(USAGE.into());
    }
    Ok((PathBuf::from(input), PathBuf::from(output)))
}

fn read_centers(input: &Path) -> Result<(CenterIndex, Shards), Box<dyn Error>> {
    let bytes = fs::read(input)?;
    let document: Value = serde_json::from_slice(&bytes)?;
    collect(&document)
}

fn write_archive(output: &Path, index: CenterIndex, shards: Shards) -> Result<(), Box<dyn Error>> {
    let index_value = json!({
        "source": SOURCE,
        "usage": "Derived from ETC material; non-commercial use only.",
        "schema_version": SCHEMA_VERSION,
        "shard_size": SHARD_SIZE,
        "center_count": index.len(),
        "centers": index
            .into_iter()
            .map(|(id, (name, shard))| (id.to_string(), json!({"name": name, "shard": shard})))
            .collect::<Map<String, Value>>(),
    });

    let file = fs::File::create(output)?;
    let mut archive = zip::ZipWriter::new(BufWriter::new(file));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644);

    archive.start_file(INDEX_ENTRY, options)?;
    archive.write_all(&serde_json::to_vec(&index_value)?)?;

    for (shard, records) in shards {
        let mut centers = Map::new();
        for record in records {
            let mut detail = Map::new();
            detail.insert("kind".to_owned(), Value::String(record.kind));
            detail.insert("coordinates".to_owned(), Value::String(record.coordinates));
            if let Some(description) = record.description {
                detail.insert("description".to_owned(), Value::String(description));
            }
            centers.insert(record.id.to_string(), Value::Object(detail));
        }
        let value = json!({
            "schema_version": SCHEMA_VERSION,
            "shard": shard,
            "centers": centers,
        });
        archive.start_file(shard_entry_name(shard), options)?;
        archive.write_all(&serde_json::to_vec(&value)?)?;
    }
    archive.finish()?;
    Ok(())
}

fn collect(document: &Value) -> Result<(CenterIndex, Shards), Box<dyn Error>> {
    let centers = document
        .get("centers")
        .and_then(Value::as_array)
        .ok_or("input has no centers array")?;
    let mut index = BTreeMap::new();
    let mut shards: Shards = BTreeMap::new();
    for center in centers {
        let id = center
            .get("id")
            .and_then(Value::as_u64)
            .map(u32::try_from)
            .and_then(Result::ok)
            .filter(|id| *id > 0)
            .ok_or("center has no positive 32-bit id")?;
        let name = string_field(center, "name", id)?;
        let kind = string_field(center, "kind", id)?;
        if kind != "barycentric" && kind != "trilinear" {
            return Err(format!("X({id}) has unknown kind {kind:?}").into());
        }
        let coordinates = string_field(center, "coordinates", id)?;
        let description = center
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let shard = shard_for_id(id);
        if index.insert(id, (name.clone(), shard)).is_some() {
            return Err(format!("duplicate center id X({id})").into());
        }
        shards.entry(shard).or_default().push(Record {
            id,
            kind,
            coordinates,
            description,
        });
    }
    for records in shards.values_mut() {
        records.sort_by_key(|record| record.id);
    }
    Ok((index, shards))
}

fn string_field(center: &Value, field: &str, id: u32) -> Result<String, Box<dyn Error>> {
    center
        .get(field)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("X({id}) has no {field}").into())
}
