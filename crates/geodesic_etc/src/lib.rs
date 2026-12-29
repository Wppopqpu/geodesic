//! External Encyclopedia of Triangle Centers (ETC) data and ETC expression
//! evaluation.
//!
//! The external archive in `assets/etc_centers.zip` is derived from Clark Kimberling's
//! Encyclopedia of Triangle Centers, <https://faculty.evansville.edu/ck6/encyclopedia/etc.html>.
//! It is distributed for non-commercial use only. The Geodesic asset manifest
//! (`assets/ASSET_MANIFEST.md`) records the source, attribution, and license
//! note for the derived archive.
//!
//! The archive has one index entry and id-range shards, so the index loads
//! lazily and a shard is decompressed only when one of its centers is
//! requested. Regenerate it with
//! `cargo run -p geodesic_etc --example generate_archive -- <input.json> <output.zip>`.
#![forbid(unsafe_code)]

mod catalog;
mod center;
mod error;
mod expression;
mod triangle;

pub use catalog::{CenterCatalog, INDEX_ENTRY, SHARD_SIZE, shard_entry_name, shard_for_id};
pub use center::{Center, CenterDetail, CenterKind};
pub use error::EtcError;
pub use expression::evaluate as evaluate_expression;
pub use triangle::{Extraversion, ReferenceTriangle};
