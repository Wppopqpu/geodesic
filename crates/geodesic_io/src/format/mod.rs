//! Versioned S-expression persistence: canonical saving and validated loading.
//!
//! The implementation is grouped by direction and concern: [`save`] writes a
//! project, [`load`] parses one back, [`metadata`] persists project-level
//! metadata, [`style`] and [`transform`] own their nested forms, and [`values`]
//! holds the primitive `lexpr` accessors shared by the readers.

mod load;
mod metadata;
mod save;
mod style;
mod transform;
mod values;

pub use load::load;
pub use save::save;
