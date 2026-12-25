//! Back-key and lifecycle bridge between `MainActivity` and the GUI.
//!
//! `MainActivity` forwards back presses and pause/stop events as static native
//! calls. This module turns them into GUI requests and implements the reverse
//! direction: when the GUI decides to leave, it moves the activity's task to
//! the background on the Java main thread.

use bevy::android::{ANDROID_APP, android_activity::AndroidApp};
use jni::{JValue, JavaVM, jni_sig, jni_str, objects::JObject, sys::jobject};

/// Receives one back press from `MainActivity`.
#[unsafe(no_mangle)]
#[allow(
    unreachable_pub,
    reason = "The JVM resolves this symbol from MainActivity by name, not through the Rust module tree."
)]
pub extern "system" fn Java_org_geodesic_app_MainActivity_nativeBackPressed(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
) {
    geodesic_gui::request_back();
}

/// Receives the activity pause event, before the event loop suspends.
#[unsafe(no_mangle)]
#[allow(
    unreachable_pub,
    reason = "The JVM resolves this symbol from MainActivity by name, not through the Rust module tree."
)]
pub extern "system" fn Java_org_geodesic_app_MainActivity_nativeOnPause(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
) {
    geodesic_gui::request_autosave_and_wait(std::time::Duration::from_millis(250));
}

/// Receives the activity stop event.
#[unsafe(no_mangle)]
#[allow(
    unreachable_pub,
    reason = "The JVM resolves this symbol from MainActivity by name, not through the Rust module tree."
)]
pub extern "system" fn Java_org_geodesic_app_MainActivity_nativeOnStop(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
) {
    geodesic_gui::request_autosave_and_wait(std::time::Duration::from_millis(250));
}

/// Moves the activity's task to the background, keeping the process alive for
/// the pending save.
pub(crate) fn move_task_to_back() {
    let Some(app) = ANDROID_APP.get() else {
        return;
    };
    let app = app.clone();
    let leave_app = app.clone();
    app.run_on_java_main_thread(Box::new(move || {
        if let Err(error) = call_move_task_to_back(&leave_app) {
            bevy::log::warn!("could not move the task to the background: {error}");
        }
    }));
}

/// Invokes `Activity.moveTaskToBack(true)` on the activity.
///
/// The activity reference is unowned: it stays valid while `app` lives, so it
/// is cast without taking ownership of the JNI global reference.
fn call_move_task_to_back(app: &AndroidApp) -> Result<(), String> {
    // SAFETY: `app` owns the JVM pointer for the process lifetime, and this
    // closure runs on the Java main thread, which is already attached.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        let activity_ptr = app.activity_as_ptr() as jobject;
        // SAFETY: `app` keeps the activity global reference alive, and the
        // returned cast does not take ownership of it.
        let activity = unsafe { env.as_cast_raw::<JObject>(&activity_ptr)? };
        env.call_method(
            &activity,
            jni_str!("moveTaskToBack"),
            jni_sig!((nonRoot: jboolean) -> jboolean),
            &[JValue::Bool(true)],
        )?;
        Ok(())
    })
    .map_err(|error| format!("could not call MainActivity: {error}"))
}
