//! Android `cdylib` entry point for the Geodesic GUI.
//!
//! The GUI itself lives in `geodesic_gui`; this crate only provides the
//! `#[bevy_main]` process entry the Android game activity invokes, keeping the
//! `forbid(unsafe_code)` guarantee in the GUI crate intact.
#![allow(
    unsafe_code,
    reason = "`#[bevy_main]` expands to an `#[unsafe(no_mangle)]` entry point."
)]

use bevy::prelude::bevy_main;

#[bevy_main]
pub fn main() {
    geodesic_gui::run();
}
