//! Soft-keyboard integration for touch platforms.
//!
//! Android reports the IME inset from `MainActivity` because winit's Android
//! backend does not resize the window for the keyboard ("TODO: notify
//! application of content rect change"). The value arrives in logical points
//! and pads the bottom panels. Showing and hiding the keyboard is delegated to
//! the platform adapter: `geodesic_android` registers a handler which calls
//! `MainActivity`.
//!
//! winit's Android backend emits no `Ime` events, so `bevy_egui`'s IME path
//! cannot produce text there. `MainActivity` hears `GameActivity`'s own IME
//! editor through `stateChanged`, reduces it to text and backspaces, and sends
//! them here through JNI. A Bevy system drains the queue and writes
//! [`EguiInputEvent`]s, the supported injection point, into the primary egui
//! context.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use bevy::prelude::{Entity, MessageWriter, Query, With};
use bevy_egui::input::EguiInputEvent;
use bevy_egui::{PrimaryEguiContext, egui};

use crate::state::UiPlatform;

/// Largest inset accepted from the platform, in logical points.
///
/// A corrupt bridge value must not push the whole interface off screen.
const MAX_KEYBOARD_INSET: f32 = 2000.0;

/// Bottom IME inset in logical points, stored as `f32` bits.
static KEYBOARD_INSET: AtomicU32 = AtomicU32::new(0);

/// Platform handler which shows or hides the soft keyboard.
type SoftKeyboardHandler = Box<dyn Fn(bool) + Send + Sync>;

/// Platform handler which mirrors text into the IME editor.
type TextInputHandler = Box<dyn Fn(&str) + Send + Sync>;

static KEYBOARD_HANDLER: OnceLock<SoftKeyboardHandler> = OnceLock::new();

static TEXT_HANDLER: OnceLock<TextInputHandler> = OnceLock::new();

/// Last visibility requested through the handler, so idle frames do not cross
/// JNI again. Cleared when the reported IME inset returns to zero.
static KEYBOARD_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Records the soft keyboard inset reported by the host platform.
///
/// `MainActivity` converts the IME inset from pixels to density-independent
/// pixels before calling this, so the value is in the same logical points as
/// egui.
pub fn set_keyboard_inset(points: f32) {
    note_keyboard_inset(&KEYBOARD_INSET, &KEYBOARD_REQUESTED, points);
}

/// Registers the platform's soft-keyboard handler.
///
/// Android installs a handler which calls `MainActivity` through JNI. Desktop
/// builds never register one, so visibility requests are no-ops there.
pub fn set_soft_keyboard_handler(handler: impl Fn(bool) + Send + Sync + 'static) {
    let _ = KEYBOARD_HANDLER.set(Box::new(handler));
}

/// Registers the platform handler which mirrors focused text into the IME.
///
/// Android installs one; desktop builds keep their native text input.
pub fn set_text_input_handler(handler: impl Fn(&str) + Send + Sync + 'static) {
    let _ = TEXT_HANDLER.set(Box::new(handler));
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
/// Requests are deduplicated against the last reported state: the IME inset
/// returning to zero clears the shown marker, so a keyboard the system hid on
/// its own can be requested again. Without a registered handler (desktop,
/// tests) this is a no-op.
pub(crate) fn request_soft_keyboard(visible: bool) {
    let Some(handler) = KEYBOARD_HANDLER.get() else {
        return;
    };
    let changed = if visible {
        !KEYBOARD_REQUESTED.swap(true, Ordering::Relaxed)
    } else {
        take_hide_request(&KEYBOARD_REQUESTED)
    };
    if changed {
        handler(visible);
    }
}

/// Mirrors text into the platform IME editor when a handler is registered.
fn request_text_sync(text: &str) {
    if let Some(handler) = TEXT_HANDLER.get() {
        handler(text);
    }
}

fn store_keyboard_inset(cell: &AtomicU32, points: f32) {
    cell.store(keyboard_padding(points).to_bits(), Ordering::Relaxed);
}

fn load_keyboard_inset(cell: &AtomicU32) -> f32 {
    f32::from_bits(cell.load(Ordering::Relaxed))
}

/// Stores the inset and clears the shown marker once the keyboard is gone.
fn note_keyboard_inset(cell: &AtomicU32, requested: &AtomicBool, points: f32) {
    let padding = keyboard_padding(points);
    store_keyboard_inset(cell, padding);
    if padding <= f32::EPSILON {
        requested.store(false, Ordering::Relaxed);
    }
}

/// Clears the shown marker, reporting whether a hide still needs forwarding.
fn take_hide_request(requested: &AtomicBool) -> bool {
    requested.swap(false, Ordering::Relaxed)
}

/// What the IME bridge should do after a focused text input was registered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextInputAction {
    /// The input and its text are already mirrored.
    None,
    /// Only the text changed.
    Sync,
    /// A different input gained focus.
    ShowAndSync,
}

/// Tracks the focused egui text input and the text last mirrored to the IME.
#[derive(Debug, Default, PartialEq, Eq)]
struct TextInputSync {
    /// Input which owned the IME, if one had focus.
    focused: Option<egui::Id>,
    /// Text last mirrored, so unchanged frames skip the platform call.
    sent: Option<String>,
}

impl TextInputSync {
    /// Records a focused input and reports what still needs sending.
    fn focused(&mut self, id: egui::Id, text: &str) -> TextInputAction {
        let new_focus = self.focused != Some(id);
        self.focused = Some(id);
        if new_focus {
            self.sent = Some(text.to_owned());
            TextInputAction::ShowAndSync
        } else if self.sent.as_deref() == Some(text) {
            TextInputAction::None
        } else {
            self.sent = Some(text.to_owned());
            TextInputAction::Sync
        }
    }

    /// Ends one UI pass, reporting whether the keyboard should hide.
    fn end_pass(&mut self, has_focus: bool) -> bool {
        if has_focus {
            return false;
        }
        self.sent = None;
        self.focused.take().is_some()
    }
}

/// State shared between the `TextEdit` helpers and the end-of-pass check.
static TEXT_INPUT: OnceLock<Mutex<TextInputSync>> = OnceLock::new();

fn text_input_sync() -> &'static Mutex<TextInputSync> {
    TEXT_INPUT.get_or_init(|| Mutex::new(TextInputSync::default()))
}

/// Registers the focused text input with the IME bridge.
///
/// Call right after drawing a `TextEdit` on touch platforms. The first frame
/// of focus shows the keyboard; later frames only mirror changed text, so
/// repeated frames and touch controls do not restart the IME.
pub(crate) fn focused_text_input(platform: UiPlatform, response: &egui::Response, text: &str) {
    if !platform.touch {
        return;
    }
    if response.clicked() {
        request_soft_keyboard(true);
    }
    if !response.has_focus() {
        return;
    }
    let action = lock(text_input_sync()).focused(response.id, text);
    match action {
        TextInputAction::ShowAndSync => {
            // Mirror first: the IME reads the editor text when it attaches.
            request_text_sync(text);
            request_soft_keyboard(true);
        }
        TextInputAction::Sync => request_text_sync(text),
        TextInputAction::None => {}
    }
}

/// Returns keyboard focus to the text input that owned the IME.
///
/// egui surrenders a text edit's focus when another widget is clicked. Touch
/// chrome which keeps editing calls this so the IME is not dismissed.
pub(crate) fn refocus_last_text_input(context: &egui::Context) {
    let focused = lock(text_input_sync()).focused;
    if let Some(id) = focused {
        context.memory_mut(|memory| memory.request_focus(id));
    }
}

/// Hides the keyboard after a UI pass if no text input holds focus.
pub(crate) fn finish_text_input_pass(context: &egui::Context, platform: UiPlatform) {
    if !platform.touch {
        return;
    }
    let hide = {
        let mut sync = lock(text_input_sync());
        let has_focus = sync
            .focused
            .is_some_and(|id| context.memory(|memory| memory.has_focus(id)));
        sync.end_pass(has_focus)
    };
    if hide {
        request_soft_keyboard(false);
    }
}

/// One input forwarded from the Android IME.
#[derive(Clone, Debug, PartialEq, Eq)]
enum CommandInput {
    Text(String),
    Key(CommandKey),
}

impl CommandInput {
    /// The egui event this input injects into the command bar.
    fn to_egui_event(&self) -> egui::Event {
        match self {
            Self::Text(text) => egui::Event::Text(text.clone()),
            Self::Key(key) => egui::Event::Key {
                key: key.to_egui(),
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        }
    }
}

/// A non-text key forwarded from the Android IME.
///
/// The discriminants are the codes sent by `MainActivity`; keep them in sync
/// with the `COMMAND_KEY_*` constants there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CommandKey {
    Enter = 0,
    Backspace = 1,
    ArrowUp = 2,
    ArrowDown = 3,
    ArrowLeft = 4,
    ArrowRight = 5,
}

impl CommandKey {
    /// Decodes the code `MainActivity` sends over JNI.
    #[must_use]
    pub const fn from_code(code: i32) -> Option<Self> {
        match code {
            0 => Some(Self::Enter),
            1 => Some(Self::Backspace),
            2 => Some(Self::ArrowUp),
            3 => Some(Self::ArrowDown),
            4 => Some(Self::ArrowLeft),
            5 => Some(Self::ArrowRight),
            _ => None,
        }
    }

    const fn to_egui(self) -> egui::Key {
        match self {
            Self::Enter => egui::Key::Enter,
            Self::Backspace => egui::Key::Backspace,
            Self::ArrowUp => egui::Key::ArrowUp,
            Self::ArrowDown => egui::Key::ArrowDown,
            Self::ArrowLeft => egui::Key::ArrowLeft,
            Self::ArrowRight => egui::Key::ArrowRight,
        }
    }
}

/// Input committed by the Android IME, waiting for the next Bevy frame.
static COMMAND_INPUT: OnceLock<Mutex<VecDeque<CommandInput>>> = OnceLock::new();

fn command_input_queue() -> &'static Mutex<VecDeque<CommandInput>> {
    COMMAND_INPUT.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// Queues committed text from the Android IME.
///
/// Called on the Java UI thread through the JNI bridge in `geodesic_android`.
pub fn push_command_text(text: String) {
    lock(command_input_queue()).push_back(CommandInput::Text(text));
}

/// Queues a key from the Android IME.
pub fn push_command_key(key: CommandKey) {
    lock(command_input_queue()).push_back(CommandInput::Key(key));
}

fn drain_command_input() -> Vec<CommandInput> {
    lock(command_input_queue()).drain(..).collect()
}

/// Writes forwarded IME input into the primary egui context.
///
/// Runs before `bevy_egui` builds its `RawInput`, so injected events reach the
/// focused command-bar text edit in the same frame.
pub(crate) fn forward_command_input(
    mut egui_input: MessageWriter<EguiInputEvent>,
    contexts: Query<Entity, With<PrimaryEguiContext>>,
) {
    let Ok(context) = contexts.single() else {
        return;
    };
    for input in drain_command_input() {
        egui_input.write(EguiInputEvent {
            context,
            event: input.to_egui_event(),
        });
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::{
        CommandInput, CommandKey, TextInputAction, TextInputSync, drain_command_input,
        keyboard_padding, load_keyboard_inset, note_keyboard_inset, push_command_key,
        push_command_text, store_keyboard_inset, take_hide_request,
    };
    use bevy_egui::egui;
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
    fn a_zero_inset_clears_the_requested_keyboard() {
        let cell = AtomicU32::new(0);
        let requested = AtomicBool::new(true);
        note_keyboard_inset(&cell, &requested, 280.0);
        assert!(requested.load(std::sync::atomic::Ordering::Relaxed));
        note_keyboard_inset(&cell, &requested, 0.0);
        assert!(!requested.load(std::sync::atomic::Ordering::Relaxed));
        assert!(load_keyboard_inset(&cell).abs() < f32::EPSILON);
    }

    #[test]
    fn focusing_one_input_shows_once_and_mirrors_text_changes() {
        let mut sync = TextInputSync::default();
        let input = egui::Id::new("command_input");
        assert_eq!(sync.focused(input, "first"), TextInputAction::ShowAndSync);
        assert_eq!(sync.focused(input, "first"), TextInputAction::None);
        assert_eq!(sync.focused(input, "first!"), TextInputAction::Sync);
        assert_eq!(sync.focused(input, "first!"), TextInputAction::None);
    }

    #[test]
    fn moving_focus_resynchronizes_even_with_the_same_text() {
        let mut sync = TextInputSync::default();
        let first = egui::Id::new("preset_name");
        let second = egui::Id::new("caption");
        assert_eq!(sync.focused(first, "same"), TextInputAction::ShowAndSync);
        assert_eq!(sync.focused(second, "same"), TextInputAction::ShowAndSync);
    }

    #[test]
    fn ending_a_pass_without_focus_requests_one_hide() {
        let mut sync = TextInputSync::default();
        let input = egui::Id::new("command_input");
        sync.focused(input, "text");
        assert!(!sync.end_pass(true), "a focused input keeps the keyboard");
        assert!(sync.end_pass(false), "losing focus hides it");
        assert!(!sync.end_pass(false), "the hide is requested once");
        assert_eq!(
            sync.focused(input, "text"),
            TextInputAction::ShowAndSync,
            "refocusing starts a new session",
        );
    }

    #[test]
    fn repeated_hide_requests_are_forwarded_once() {
        let requested = AtomicBool::new(false);
        assert!(!take_hide_request(&requested), "nothing was shown");
        requested.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(take_hide_request(&requested));
        assert!(!take_hide_request(&requested));
    }

    #[test]
    fn command_key_codes_match_the_java_constants() {
        let keys = [
            (0, CommandKey::Enter),
            (1, CommandKey::Backspace),
            (2, CommandKey::ArrowUp),
            (3, CommandKey::ArrowDown),
            (4, CommandKey::ArrowLeft),
            (5, CommandKey::ArrowRight),
        ];
        for (code, key) in keys {
            assert_eq!(CommandKey::from_code(code), Some(key));
        }
        assert_eq!(CommandKey::from_code(6), None);
        assert_eq!(CommandKey::from_code(-1), None);
    }

    #[test]
    fn command_input_becomes_text_and_pressed_key_events() {
        assert_eq!(
            CommandInput::Text("point".to_owned()).to_egui_event(),
            egui::Event::Text("point".to_owned()),
        );
        assert_eq!(
            CommandInput::Key(CommandKey::Backspace).to_egui_event(),
            egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        );
    }

    #[test]
    fn queued_ime_input_drains_in_order() {
        push_command_text("li".to_owned());
        push_command_key(CommandKey::Enter);
        assert_eq!(
            drain_command_input(),
            vec![
                CommandInput::Text("li".to_owned()),
                CommandInput::Key(CommandKey::Enter),
            ],
        );
        assert_eq!(drain_command_input(), Vec::new());
    }
}
