//! Soft-keyboard bridge between the GUI and `MainActivity`.
//!
//! `MainActivity` owns the IME inset listener and the text editor that
//! GameActivity serves to the IME. This module forwards the GUI's visibility
//! requests to Java on the main thread, keeps the editor text in sync, and
//! hands the reported inset to `geodesic_gui`.

use bevy::android::{ANDROID_APP, android_activity::AndroidApp};
use geodesic_gui::CommandKey;
use jni::{
    JValue, JavaVM,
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

/// Receives committed text from `MainActivity`'s IME editor.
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

/// Shows or hides the soft keyboard of GameActivity's IME editor.
pub(crate) fn request_visible(visible: bool) {
    let Some(app) = ANDROID_APP.get() else {
        return;
    };
    let app = app.clone();
    let keyboard_app = app.clone();
    app.run_on_java_main_thread(Box::new(move || {
        if visible {
            keyboard_app.show_soft_input(true);
        } else {
            keyboard_app.hide_soft_input(true);
        }
    }));
}

/// Mirrors the focused text input into GameActivity's IME editor.
pub(crate) fn sync_text(text: &str) {
    let Some(app) = ANDROID_APP.get() else {
        return;
    };
    let app = app.clone();
    let text_app = app.clone();
    let text = text.to_owned();
    app.run_on_java_main_thread(Box::new(move || {
        if let Err(error) = set_ime_text(&text_app, &text) {
            bevy::log::warn!("could not sync the text input: {error}");
        }
    }));
}

/// Mirrors text into `MainActivity`'s IME editor.
///
/// The activity reference is unowned: it stays valid while `app` lives, so it
/// is cast without taking ownership of the JNI global reference.
fn set_ime_text(app: &AndroidApp, text: &str) -> Result<(), String> {
    // SAFETY: `app` owns the JVM pointer for the process lifetime, and this
    // closure runs on the Java main thread, which is already attached.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        let activity_ptr = app.activity_as_ptr() as jobject;
        // SAFETY: `app` keeps the activity global reference alive, and the
        // returned cast does not take ownership of it.
        let activity = unsafe { env.as_cast_raw::<JObject>(&activity_ptr)? };
        let text = JString::from_str(env, text)?;
        env.call_method(
            &activity,
            jni_str!("setImeText"),
            jni_sig!((text: JString) -> void),
            &[JValue::Object(&text)],
        )?;
        Ok(())
    })
    .map_err(|error| format!("could not call MainActivity: {error}"))
}
