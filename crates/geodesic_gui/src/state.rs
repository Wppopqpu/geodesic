use std::ops::{Deref, DerefMut};

use bevy::prelude::{Resource, Vec2};
use geodesic_core::{Label, ProjectiveLine, ProjectivePoint};
use geodesic_document::{MarkKind, Project};

use crate::history::History;

pub(crate) use crate::tool::ActiveTool;
pub(crate) use crate::workspace::{Document, DocumentId, LispDraftState, MarkPending, Workspace};

pub(crate) const SIDE_PANEL_WIDTH: f32 = 220.0;
/// Two stacked rows: the menu row and the construction-tool row.
pub(crate) const TOOLBAR_HEIGHT: f32 = 64.0;
/// Desktop document tab strip; touch uses one [`TOUCH_TARGET`] row.
pub(crate) const TAB_STRIP_HEIGHT: f32 = 26.0;
pub(crate) const COMMAND_BAR_HEIGHT: f32 = 44.0;
/// Minimum finger-sized hit target on touch platforms, in logical points.
pub(crate) const TOUCH_TARGET: f32 = 44.0;
/// Touch toolbar: two 44-point rows, their spacing, and the panel margin.
pub(crate) const TOUCH_TOOLBAR_HEIGHT: f32 = 104.0;
/// Touch side panels: wide enough for 44-point controls with readable labels.
pub(crate) const TOUCH_SIDE_PANEL_WIDTH: f32 = 260.0;
/// Touch command strip: a 44-point input plus the panel margin.
pub(crate) const TOUCH_COMMAND_BAR_HEIGHT: f32 = 52.0;
pub(crate) const MESSAGE_BAR_VERTICAL_PADDING: f32 = 8.0;
pub(crate) const LISP_DRAFT_DEBOUNCE_SECONDS: f64 = 0.3;
/// Opacity multiplier for hidden objects on the canvas.
pub(crate) const HIDDEN_OBJECT_OPACITY: f32 = 0.1;
/// Opacity multiplier for hidden objects while the show/hide tool is active.
pub(crate) const HIDDEN_OBJECT_TOOL_OPACITY: f32 = 0.25;

/// Transient state of the command-bar completion popup.
#[derive(Default)]
pub(crate) struct CompletionUi {
    /// Text the popup was computed for; a change resets the highlight.
    pub(crate) query: String,
    /// Highlighted candidate.
    pub(crate) index: usize,
    /// Whether Escape hid the popup for the current text.
    pub(crate) dismissed: bool,
}

/// Modifiers a touch interface has latched on, standing in for held keys.
///
/// A latched modifier stays active until the interface clears it, so a tap can
/// substitute for holding Alt, Shift, or Ctrl. A keyboard leaves every field
/// false.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ModifierLatch {
    /// Alt, for the alternate tool and marking modes.
    pub(crate) alt: bool,
    /// Shift, Ctrl, or Super, for extending instead of replacing the selection.
    pub(crate) extend_selection: bool,
    /// Shift, for starting a marquee on empty canvas.
    pub(crate) marquee: bool,
}

impl ModifierLatch {
    /// Drops every latched modifier, for a tool change or a touch release.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Effective modifiers for one frame, combining held keys with latches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct InputModifiers {
    /// Alt is held or latched.
    pub(crate) alt: bool,
    /// Shift, Ctrl, or Super is held, or selection extension is latched.
    pub(crate) extend_selection: bool,
    /// Shift is held or marquee intent is latched.
    pub(crate) marquee: bool,
}

impl InputModifiers {
    /// Combines keyboard sources with latched ones; either source enables a flag.
    pub(crate) const fn from_sources(
        keyboard_alt: bool,
        keyboard_extend_selection: bool,
        keyboard_shift: bool,
        latch: ModifierLatch,
    ) -> Self {
        Self {
            alt: keyboard_alt || latch.alt,
            extend_selection: keyboard_extend_selection || latch.extend_selection,
            marquee: keyboard_shift || latch.marquee,
        }
    }
}

/// Platform capabilities that change which chrome the application shows.
///
/// This is a startup fact about the device class, not a reaction to input
/// events: a desktop with a touchscreen keeps the desktop interface.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct UiPlatform {
    /// Touch-first interface, such as Android.
    pub(crate) touch: bool,
}

impl UiPlatform {
    /// Platform UI mode for the current build target.
    pub(crate) const fn from_target() -> Self {
        Self {
            touch: cfg!(target_os = "android"),
        }
    }

    /// Whether the floating touch tool HUD belongs on this platform.
    pub(crate) const fn shows_tool_hud(self) -> bool {
        self.touch
    }

    /// Whether the command bar gets its touch launcher, controls, and taller
    /// completion rows.
    pub(crate) const fn shows_command_touch_ui(self) -> bool {
        self.touch
    }

    /// Height of the top toolbar: two touch rows on touch, the compact
    /// desktop toolbar otherwise.
    pub(crate) const fn toolbar_height(self) -> f32 {
        if self.touch {
            TOUCH_TOOLBAR_HEIGHT
        } else {
            TOOLBAR_HEIGHT
        }
    }

    /// Default width of the algebra and style side panels.
    pub(crate) const fn side_panel_width(self) -> f32 {
        if self.touch {
            TOUCH_SIDE_PANEL_WIDTH
        } else {
            SIDE_PANEL_WIDTH
        }
    }

    /// Height of the document tab strip: one finger row on touch.
    pub(crate) const fn tab_strip_height(self) -> f32 {
        if self.touch {
            TOUCH_TARGET
        } else {
            TAB_STRIP_HEIGHT
        }
    }

    /// Height of the command-bar input strip.
    pub(crate) const fn command_bar_height(self) -> f32 {
        if self.touch {
            TOUCH_COMMAND_BAR_HEIGHT
        } else {
            COMMAND_BAR_HEIGHT
        }
    }
}

/// A camera change requested by toolbar buttons, applied on the next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViewRequest {
    /// Halve the visible world span.
    ZoomIn,
    /// Double the visible world span.
    ZoomOut,
    /// Return to the default scale and center.
    Reset,
}

/// Global application UI state.
///
/// The open projects live in [`GuiState::workspace`]. While the GUI still has
/// one canvas pane, [`GuiState`] dereferences to the active [`Document`], so
/// per-document fields (`project`, `history`, `selected`, ...) read and write the
/// active document. There is no second copy of them on [`GuiState`].
#[derive(Resource)]
pub(crate) struct GuiState {
    /// Every open document and the active one.
    pub(crate) workspace: Workspace,
    pub(crate) command: String,
    pub(crate) command_bar_visible: bool,
    pub(crate) command_bar_focus_requested: bool,
    /// Caret position to restore after a touch control edits the command.
    pub(crate) command_cursor_request: Option<usize>,
    pub(crate) command_history: Vec<String>,
    pub(crate) history_cursor: Option<usize>,
    /// Transient state of the command-bar completion popup.
    pub(crate) completion: CompletionUi,
    pub(crate) message: String,
    pub(crate) algebra_width: f32,
    pub(crate) style_width: f32,
    /// Draft name for creating or renaming a style preset.
    pub(crate) style_preset_name: String,
    /// Objects under the cursor that the active tool could use next.
    pub(crate) hovered: Vec<Label>,
    /// Active selection rectangle while extending the selection on the canvas.
    pub(crate) marquee: Option<Marquee>,
    pub(crate) context_menu: Option<CanvasContextMenu>,
    /// Canvas position where a potential context-menu click began.
    pub(crate) context_click_origin: Option<Vec2>,
    /// Press on an object, promoted to a real drag only after pointer movement.
    pub(crate) dragging: Option<DragGesture>,
    pub(crate) preview: Option<DragPreview>,
    /// Latest cursor position in world coordinates while over the canvas.
    pub(crate) cursor_world: Option<Vec2>,
    pub(crate) pan_cursor: Option<Vec2>,
    /// Present only while a middle-button pan that began on the canvas is active.
    pub(crate) middle_pan_cursor: Option<Vec2>,
    pub(crate) bottom_ui_height: f32,
    /// Horizontal position of the toolbar's overflow viewport in logical pixels.
    pub(crate) toolbar_scroll_offset: f32,
    /// Whether the toolbar's content exceeded its viewport in the previous frame.
    pub(crate) toolbar_overflows: bool,
    /// The currently open product attribution dialog, if any.
    pub(crate) about_dialog: Option<AboutDialog>,
    pub(crate) active_tool: ActiveTool,
    /// Touch-latched stand-ins for held modifier keys.
    pub(crate) modifier_latch: ModifierLatch,
    /// Kind recorded by the marking tool.
    pub(crate) mark_kind: MarkKind,
    pub(crate) regular_polygon_sides: u32,
    /// How the rotation tools derive their transform from clicked points.
    pub(crate) similarity_source: SimilaritySourceChoice,
    /// Deferred zoom or reset requested by the toolbar.
    pub(crate) view_request: Option<ViewRequest>,
    /// A dirty document whose tab close waits for Save, Discard or Cancel.
    pub(crate) close_prompt: Option<DocumentId>,
    /// Document that closes when its in-flight save succeeds.
    pub(crate) close_after_save: Option<DocumentId>,
}

impl Default for GuiState {
    fn default() -> Self {
        Self {
            workspace: Workspace::default(),
            command: String::new(),
            command_bar_visible: false,
            command_bar_focus_requested: false,
            command_cursor_request: None,
            command_history: Vec::new(),
            history_cursor: None,
            completion: CompletionUi::default(),
            message: String::new(),
            algebra_width: SIDE_PANEL_WIDTH,
            style_width: SIDE_PANEL_WIDTH,
            style_preset_name: String::new(),
            hovered: Vec::new(),
            marquee: None,
            context_menu: None,
            context_click_origin: None,
            dragging: None,
            preview: None,
            cursor_world: None,
            pan_cursor: None,
            middle_pan_cursor: None,
            bottom_ui_height: 0.0,
            toolbar_scroll_offset: 0.0,
            toolbar_overflows: false,
            about_dialog: None,
            active_tool: ActiveTool::default(),
            modifier_latch: ModifierLatch::default(),
            mark_kind: MarkKind::default(),
            regular_polygon_sides: 0,
            similarity_source: SimilaritySourceChoice::default(),
            view_request: None,
            close_prompt: None,
            close_after_save: None,
        }
    }
}

impl Deref for GuiState {
    type Target = Document;

    fn deref(&self) -> &Self::Target {
        self.workspace.active()
    }
}

impl DerefMut for GuiState {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.workspace.active_mut()
    }
}

/// The point sequence a rotation tool reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SimilaritySourceChoice {
    /// A center and one corresponding pair.
    #[default]
    CenterPair,
    /// Two corresponding pairs without an explicit center.
    TwoPairs,
}

impl GuiState {
    /// The next input the active tool expects.
    pub(crate) fn tool_hint(&self) -> &'static str {
        self.active_tool
            .input_hint(self.tool_inputs.len(), self.similarity_source)
    }

    /// Activates a tool and resets its transient input state.
    ///
    /// Choosing the move tool keeps the current selection; every other tool
    /// starts from a clean selection.
    pub(crate) fn select_tool(&mut self, tool: ActiveTool) {
        if tool != ActiveTool::Move {
            self.clear_selection();
        }
        self.set_active_tool(tool);
        self.tool_inputs.clear();
        self.regular_polygon_input = None;
        self.mark_pending = None;
        self.message = self.tool_hint().to_owned();
    }

    /// Changes the active tool and drops latched modifiers that belonged to it.
    pub(crate) fn set_active_tool(&mut self, tool: ActiveTool) {
        self.active_tool = tool;
        self.modifier_latch.clear();
    }
}

/// A canvas selection rectangle in viewport-local pixels, with the origin at
/// the window center and y pointing up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Marquee {
    pub(crate) start: Vec2,
    pub(crate) current: Vec2,
}

impl Marquee {
    /// Returns the rectangle as `(minimum, maximum)` corners.
    pub(crate) fn bounds(self) -> (Vec2, Vec2) {
        (self.start.min(self.current), self.start.max(self.current))
    }
}

/// Canvas-local object actions opened with the secondary mouse button.
#[derive(Clone, Debug)]
pub(crate) struct CanvasContextMenu {
    pub(crate) screen_position: Vec2,
    /// The selected object whose actions this menu controls.
    pub(crate) target: Label,
    /// Other objects hit at the same location, available through Select Another.
    pub(crate) alternatives: Vec<Label>,
}

/// A visible product-attribution surface.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AboutDialog;

impl GuiState {
    /// A fresh state showing one project with an empty selection and history.
    pub(crate) fn for_project(project: Project) -> Self {
        let mut state = Self::default();
        state.workspace.active_mut().replace_project(project);
        state
    }

    /// Applies a valid draft after the debounce interval without executing scripts.
    pub(crate) fn reconcile_lisp_draft(&mut self, now_seconds: f64) {
        let LispDraftState::Pending { changed_at_seconds } = self.lisp_draft.state else {
            return;
        };
        if now_seconds - changed_at_seconds < LISP_DRAFT_DEBOUNCE_SECONDS {
            return;
        }
        match geodesic_io::load(&self.lisp_draft.source) {
            Ok(project) => {
                self.project = project;
                self.clear_selection();
                self.history = History::default();
                self.context_menu = None;
                self.context_click_origin = None;
                self.dragging = None;
                self.preview = None;
                self.tool_inputs.clear();
                self.regular_polygon_input = None;
                self.lisp_draft.state = LispDraftState::Clean;
                self.mark_edited();
                "applied Lisp draft".clone_into(&mut self.message);
            }
            Err(error) => self.lisp_draft.state = LispDraftState::Invalid(error.to_string()),
        }
    }

    /// Replaces the active document's project and clears transient canvas state.
    pub(crate) fn replace_project(&mut self, project: Project) {
        self.workspace.active_mut().replace_project(project);
        self.context_menu = None;
        self.context_click_origin = None;
        self.dragging = None;
        self.preview = None;
    }

    /// Opens a project into the workspace and shows its tab.
    pub(crate) fn open_document(&mut self, project: Project, name: String, message: String) {
        self.workspace.open(project, name);
        self.context_menu = None;
        self.context_click_origin = None;
        self.dragging = None;
        self.preview = None;
        self.message = message;
    }

    /// Whether an application dialog is open.
    pub(crate) fn has_open_dialog(&self) -> bool {
        self.about_dialog.is_some()
            || self.regular_polygon_input.is_some()
            || self.close_prompt.is_some()
    }

    /// Abandons unvalidated source and restores the canonical formal document.
    pub(crate) fn discard_lisp_draft(&mut self) {
        self.sync_lisp_draft();
        "discarded Lisp draft changes".clone_into(&mut self.message);
    }
}

/// A press on an object that becomes a drag only after the pointer moves.
///
/// A plain click keeps its selection effect and must not move the object or
/// create a history entry.
#[derive(Clone)]
pub(crate) struct DragGesture {
    /// Pointer position where the press started.
    pub(crate) origin: Vec2,
    /// Object and operation the drag would apply.
    pub(crate) target: DragTarget,
    /// Whether the pointer moved far enough to count as a drag.
    pub(crate) active: bool,
}

#[derive(Clone)]
pub(crate) enum DragTarget {
    Point(Label),
    ConstrainedPoint { label: Label, locus: Label },
    Line { label: Label, line: ProjectiveLine },
    Polygon { label: Label, origin: Vec2 },
}

#[derive(Clone)]
pub(crate) enum DragPreview {
    Point {
        label: Label,
        point: ProjectivePoint,
    },
    ConstrainedPoint {
        label: Label,
        parameter: f64,
    },
    Line {
        label: Label,
        line: ProjectiveLine,
    },
    Polygon {
        label: Label,
        delta: Vec2,
    },
}

impl GuiState {
    /// Shows or hides an object and records the change as its own undo unit.
    pub(crate) fn toggle_visibility(&mut self, label: &Label) {
        if !self.project_is_editable() {
            "resolve or discard the Lisp draft before changing visibility"
                .clone_into(&mut self.message);
            return;
        }
        if self.project.construction.is_builtin(label) {
            self.message = format!("built-in object {label} cannot be hidden");
            return;
        }
        self.record_style_edit(false);
        let visible = self.project.is_visible(label);
        self.project.set_visible(label, !visible);
        self.message = format!("{} {label}", if visible { "hid" } else { "showed" });
        self.sync_lisp_draft();
    }

    /// Replaces the canvas display settings and records them in the draft.
    ///
    /// View settings are not part of the undo history; they are persisted with
    /// the project but never change the construction.
    pub(crate) fn set_canvas(&mut self, canvas: geodesic_document::CanvasSettings) {
        if !self.project_is_editable() {
            "resolve or discard the Lisp draft before changing the view"
                .clone_into(&mut self.message);
            return;
        }
        if self.project.canvas == canvas {
            return;
        }
        self.project.canvas = canvas;
        self.sync_lisp_draft();
    }

    /// Resolved style for painting.
    ///
    /// Hidden objects stay faintly visible on the canvas whenever the ghost
    /// baseline applies, with a stronger ghost while the show/hide tool is
    /// active.
    pub(crate) fn display_style(&self, label: &Label) -> geodesic_document::ObjectStyle {
        let mut style = self.base_style(label);
        if !self.project.is_visible(label) {
            style.opacity *= f64::from(self.hidden_ghost_opacity());
        }
        style
    }

    /// Effective style before the canvas-only hidden-object ghost.
    pub(crate) fn base_style(&self, label: &Label) -> geodesic_document::ObjectStyle {
        geodesic_document::effective_style(&self.project, label)
    }

    /// Opacity multiplier for hidden objects on the canvas.
    ///
    /// The show/hide tool keeps a strong ghost so hidden objects stay usable as
    /// targets, and the Move tool ghosts only while the pointer is on the
    /// canvas. Every other tool leaves hidden objects invisible; the trimmed
    /// continuation of a line has its own minimum reveal.
    pub(crate) fn hidden_ghost_opacity(&self) -> f32 {
        if self.active_tool == ActiveTool::Visibility {
            HIDDEN_OBJECT_TOOL_OPACITY
        } else if self.active_tool == ActiveTool::Move && self.cursor_world.is_some() {
            HIDDEN_OBJECT_OPACITY
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ActiveTool, GuiState, InputModifiers, ModifierLatch};

    /// Keyboard `(alt, extend, shift)`, the latch, and the expected effective
    /// `(alt, extend, marquee)` flags.
    struct Case {
        keyboard: (bool, bool, bool),
        latch: ModifierLatch,
        expected: (bool, bool, bool),
    }

    fn case(
        keyboard: (bool, bool, bool),
        latch: (bool, bool, bool),
        expected: (bool, bool, bool),
    ) -> Case {
        Case {
            keyboard,
            latch: ModifierLatch {
                alt: latch.0,
                extend_selection: latch.1,
                marquee: latch.2,
            },
            expected,
        }
    }

    #[test]
    fn input_modifiers_combine_keyboard_and_latch() {
        let cases = [
            (
                "neither source",
                case(
                    (false, false, false),
                    (false, false, false),
                    (false, false, false),
                ),
            ),
            (
                "keyboard only",
                case(
                    (true, true, true),
                    (false, false, false),
                    (true, true, true),
                ),
            ),
            (
                "latch only",
                case(
                    (false, false, false),
                    (true, true, true),
                    (true, true, true),
                ),
            ),
            (
                "both sources",
                case(
                    (true, false, true),
                    (false, true, false),
                    (true, true, true),
                ),
            ),
            (
                "keyboard and latch on every flag",
                case((true, true, true), (true, true, true), (true, true, true)),
            ),
        ];
        for (name, case) in cases {
            let (key_alt, key_extend, key_shift) = case.keyboard;
            let modifiers =
                InputModifiers::from_sources(key_alt, key_extend, key_shift, case.latch);
            assert_eq!(
                (modifiers.alt, modifiers.extend_selection, modifiers.marquee),
                case.expected,
                "case: {name}",
            );
        }
    }

    #[test]
    fn edits_make_the_document_dirty_until_a_save_finishes() {
        let mut state = GuiState::default();
        assert!(!state.is_dirty());

        state.sync_lisp_draft();
        assert!(state.is_dirty());

        state.begin_save();
        state.finish_save(true);
        assert!(!state.is_dirty());

        // An edit made after the save started is not covered by its outcome.
        state.begin_save();
        state.sync_lisp_draft();
        state.finish_save(true);
        assert!(state.is_dirty());

        // A failed save leaves the document dirty for the next attempt.
        state.begin_save();
        state.finish_save(false);
        assert!(state.is_dirty());

        state.mark_clean();
        assert!(!state.is_dirty());
    }

    #[test]
    fn changing_the_active_tool_clears_latches() {
        let mut state = GuiState {
            modifier_latch: ModifierLatch {
                alt: true,
                extend_selection: true,
                marquee: true,
            },
            ..GuiState::default()
        };
        state.select_tool(ActiveTool::Line);
        assert_eq!(state.modifier_latch, ModifierLatch::default());

        state.modifier_latch.alt = true;
        state.set_active_tool(ActiveTool::Move);
        assert_eq!(state.modifier_latch, ModifierLatch::default());
    }
}
