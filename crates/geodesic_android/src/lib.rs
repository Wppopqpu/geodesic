//! Android `cdylib` entry point for the Geodesic GUI.
//!
//! The GUI itself lives in `geodesic_gui`; this crate only provides the
//! `#[bevy_main]` process entry the Android game activity invokes, keeping the
//! `forbid(unsafe_code)` guarantee in the GUI crate intact.
#![allow(
    unsafe_code,
    reason = "`#[bevy_main]` and the JNI export expand to `#[unsafe(no_mangle)]` entry points."
)]

use bevy::prelude::bevy_main;

#[cfg(target_os = "android")]
mod file_picker;
#[cfg(target_os = "android")]
mod lifecycle;
#[cfg(target_os = "android")]
mod soft_keyboard;

#[bevy_main]
pub fn main() {
    #[cfg(target_os = "android")]
    {
        geodesic_gui::set_soft_keyboard_handler(soft_keyboard::request_visible);
        geodesic_gui::set_text_input_handler(soft_keyboard::sync_text);
        geodesic_gui::set_back_leave_handler(lifecycle::move_task_to_back);
        geodesic_gui::run_with_file_backend(file_picker::AndroidFileBackend::new());
    }
    #[cfg(not(target_os = "android"))]
    geodesic_gui::run();
}

/// Forwards Android's night-mode state to the GUI's theme hint.
///
/// `MainActivity` calls this static native method from `onCreate` and
/// `onConfigurationChanged` because winit's Android backend does not expose
/// the system theme.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_geodesic_app_MainActivity_nativeSetDarkMode(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
    dark_mode: jni::sys::jboolean,
) {
    geodesic_gui::set_system_theme_hint(!dark_mode);
}
