//! Soft-keyboard bridge between the GUI and `MainActivity`.
//!
//! `MainActivity` owns the IME inset listener and the `InputMethodManager`
//! calls. This module forwards the GUI's visibility requests to Java on the
//! main thread and hands the reported inset to `geodesic_gui`, which keeps it
//! in an atomic value read by the command bar.

use bevy::android::{ANDROID_APP, android_activity::AndroidApp};
use geodesic_gui::CommandKey;
use jni::{
    JavaVM,
    errors::ThrowRuntimeExAndDefault,
    jni_sig, jni_str,
    objects::{JObject, JString},
    sys::{jfloat, jint, jobject},
};

/// Receives the IME bottom inset from `MainActivity`, already in logical
/// points.
#[unsafe(no_mangle)]
#[allow(
    unreachable_pub,
    reason = "The JVM resolves this symbol from MainActivity by name, not through the Rust module tree."
)]
pub extern "system" fn Java_org_geodesic_app_MainActivity_nativeSetKeyboardInset(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
    inset: jfloat,
) {
    geodesic_gui::set_keyboard_inset(inset);
}

/// Receives committed text from `MainActivity`'s hidden text field.
#[unsafe(no_mangle)]
#[allow(
    unreachable_pub,
    reason = "The JVM resolves this symbol from MainActivity by name, not through the Rust module tree."
)]
pub extern "system" fn Java_org_geodesic_app_MainActivity_nativeCommandText<'caller>(
    mut unowned_env: jni::EnvUnowned<'caller>,
    _class: jni::objects::JClass<'caller>,
    text: JString<'caller>,
) {
    let converted = unowned_env.with_env(|env| text.try_to_string(env));
    let text = converted.resolve::<ThrowRuntimeExAndDefault>();
    if !text.is_empty() {
        geodesic_gui::push_command_text(text);
    }
}

/// Receives a backspace, enter, or arrow key from `MainActivity`.
///
/// The code is decoded by [`CommandKey::from_code`], which shares its
/// discriminants with the `COMMAND_KEY_*` constants in `MainActivity`.
#[unsafe(no_mangle)]
#[allow(
    unreachable_pub,
    reason = "The JVM resolves this symbol from MainActivity by name, not through the Rust module tree."
)]
pub extern "system" fn Java_org_geodesic_app_MainActivity_nativeCommandKey(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
    key: jint,
) {
    if let Some(key) = CommandKey::from_code(key) {
        geodesic_gui::push_command_key(key);
    }
}

/// Shows or hides the soft keyboard through `MainActivity`.
pub(crate) fn request_visible(visible: bool) {
    let Some(app) = ANDROID_APP.get() else {
        return;
    };
    let app = app.clone();
    let keyboard_app = app.clone();
    app.run_on_java_main_thread(Box::new(move || {
        if let Err(error) = call_main_activity(&keyboard_app, visible) {
            bevy::log::warn!("could not change the soft keyboard visibility: {error}");
        }
    }));
}

/// Invokes `showSoftInput` or `hideSoftInput` on the activity.
///
/// The activity reference is unowned: it stays valid while `app` lives, so it
/// is cast without taking ownership of the JNI global reference.
fn call_main_activity(app: &AndroidApp, visible: bool) -> Result<(), String> {
    // SAFETY: `app` owns the JVM pointer for the process lifetime, and this
    // closure runs on the Java main thread, which is already attached.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        let activity_ptr = app.activity_as_ptr() as jobject;
        // SAFETY: `app` keeps the activity global reference alive, and the
        // returned cast does not take ownership of it.
        let activity = unsafe { env.as_cast_raw::<JObject>(&activity_ptr)? };
        let method = if visible {
            jni_str!("showSoftInput")
        } else {
            jni_str!("hideSoftInput")
        };
        env.call_method(&activity, method, jni_sig!(() -> void), &[])?;
        Ok(())
    })
    .map_err(|error| format!("could not call MainActivity: {error}"))
}
