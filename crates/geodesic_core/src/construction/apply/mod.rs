//! Command application for [`Construction`](super::Construction).
//!
//! The implementation is grouped by the family of command each submodule
//! applies; validation helpers shared by those families live in
//! [`requirements`].

mod curves;
mod dependencies;
mod dispatch;
mod history;
mod intersections;
mod polygons;
mod requirements;
mod simple;
mod straight;
