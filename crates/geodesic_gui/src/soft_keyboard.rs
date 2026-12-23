//! Soft-keyboard integration for touch platforms.
//!
//! Android reports the IME inset from `MainActivity` because winit's Android
//! backend does not resize the window for the keyboard ("TODO: notify
//! application of content rect change"). The value arrives in logical points
//! and pads the bottom panels. Showing and hiding the keyboard is delegated to
//! the platform adapter: `geodesic_android` registers a handler which calls
//! `InputMethodManager` methods on `MainActivity`.
//!
//! Text input itself needs no extra plumbing: winit forwards Android IME events
//! as Bevy `Ime` messages, and `bevy_egui` turns them into `egui::Event::Ime`
//! events for the focused `TextEdit`.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Largest inset accepted from the platform, in logical points.
///
/// A corrupt bridge value must not push the whole interface off screen.
const MAX_KEYBOARD_INSET: f32 = 2000.0;

/// Bottom IME inset in logical points, stored as `f32` bits.
static KEYBOARD_INSET: AtomicU32 = AtomicU32::new(0);

/// Platform handler which shows or hides the soft keyboard.
static KEYBOARD_HANDLER: OnceLock<Box<dyn Fn(bool) + Send + Sync>> = OnceLock::new();

/// Last visibility requested through the handler, so idle frames do not cross
/// JNI again.
static KEYBOARD_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Records the soft keyboard inset reported by the host platform.
///
/// `MainActivity` converts the IME inset from pixels to density-independent
/// pixels before calling this, so the value is in the same logical points as
/// egui.
pub fn set_keyboard_inset(points: f32) {
    store_keyboard_inset(&KEYBOARD_INSET, points);
}

/// Registers the platform's soft-keyboard handler.
///
/// Android installs a handler which calls `MainActivity` through JNI. Desktop
/// builds never register one, so visibility requests are no-ops there.
pub fn set_soft_keyboard_handler(handler: impl Fn(bool) + Send + Sync + 'static) {
    let _ = KEYBOARD_HANDLER.set(Box::new(handler));
}

/// Current soft keyboard inset in logical points.
pub(crate) fn keyboard_inset() -> f32 {
    load_keyboard_inset(&KEYBOARD_INSET)
}

/// Bottom padding to reserve for the soft keyboard.
///
/// Negative, non-finite, and absurdly large values are clamped so a bad bridge
/// value cannot break the layout.
pub(crate) fn keyboard_padding(inset: f32) -> f32 {
    if !inset.is_finite() {
        return 0.0;
    }
    inset.clamp(0.0, MAX_KEYBOARD_INSET)
}

/// Asks the platform to show or hide the soft keyboard.
///
/// Without a registered handler (desktop, tests) this is a no-op.
pub(crate) fn request_soft_keyboard(visible: bool) {
    let Some(handler) = KEYBOARD_HANDLER.get() else {
        return;
    };
    if should_forward_request(&KEYBOARD_REQUESTED, visible) {
        handler(visible);
    }
}

fn store_keyboard_inset(cell: &AtomicU32, points: f32) {
    cell.store(keyboard_padding(points).to_bits(), Ordering::Relaxed);
}

fn load_keyboard_inset(cell: &AtomicU32) -> f32 {
    f32::from_bits(cell.load(Ordering::Relaxed))
}

/// Whether a visibility request differs from the last forwarded one.
fn should_forward_request(requested: &AtomicBool, visible: bool) -> bool {
    requested.swap(visible, Ordering::Relaxed) != visible
}

#[cfg(test)]
mod tests {
    use super::{
        keyboard_padding, load_keyboard_inset, should_forward_request, store_keyboard_inset,
    };
    use std::sync::atomic::{AtomicBool, AtomicU32};

    #[test]
    fn keyboard_inset_round_trips_through_the_atomic_value() {
        let cell = AtomicU32::new(0);
        store_keyboard_inset(&cell, 123.5);
        assert!((load_keyboard_inset(&cell) - 123.5).abs() < f32::EPSILON);
        store_keyboard_inset(&cell, 0.0);
        assert!(load_keyboard_inset(&cell).abs() < f32::EPSILON);
    }

    #[test]
    fn keyboard_padding_rejects_invalid_insets_and_clamps_large_ones() {
        assert!(keyboard_padding(0.0).abs() < f32::EPSILON);
        assert!((keyboard_padding(240.0) - 240.0).abs() < f32::EPSILON);
        assert!(keyboard_padding(-48.0).abs() < f32::EPSILON);
        assert!(keyboard_padding(f32::NAN).abs() < f32::EPSILON);
        assert!(keyboard_padding(f32::INFINITY).abs() < f32::EPSILON);
        assert!((keyboard_padding(1.0e9) - 2000.0).abs() < f32::EPSILON);
    }

    #[test]
    fn repeated_keyboard_requests_are_forwarded_once() {
        let requested = AtomicBool::new(false);
        assert!(should_forward_request(&requested, true));
        assert!(!should_forward_request(&requested, true));
        assert!(should_forward_request(&requested, false));
        assert!(!should_forward_request(&requested, false));
        assert!(should_forward_request(&requested, true));
    }
}
