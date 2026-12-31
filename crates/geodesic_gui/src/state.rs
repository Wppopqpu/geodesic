use std::ops::{Deref, DerefMut};

use crate::geodesic_core::{Label, PolarConicMode};
use crate::geodesic_document::{MarkKind, Project};
use bevy::prelude::{Resource, Vec2};

use crate::history::History;
use crate::localization::Localization;

pub(crate) use crate::pane::{
    CanvasContextMenu, DragGesture, DragPreview, DragTarget, Marquee, Pane, PanePointer, PaneSlot,
    PaneView,
};
pub(crate) use crate::tool::ActiveTool;
pub(crate) use crate::workspace::{Document, DocumentId, LispDraftState, MarkPending, Workspace};

pub(crate) const SIDE_PANEL_WIDTH: f32 = 220.0;
/// Inset of the floating side-panel and toolbar cards from the window edge.
pub(crate) const SIDE_PANEL_MARGIN: f32 = 6.0;
/// Collapsed side-panel rail width on desktop.
pub(crate) const SIDE_PANEL_RAIL_WIDTH: f32 = 30.0;
/// Two stacked rows: the menu row and the construction-tool row.
pub(crate) const TOOLBAR_HEIGHT: f32 = 64.0;
/// Desktop document tab strip; touch uses one [`TOUCH_TARGET`] row.
pub(crate) const TAB_STRIP_HEIGHT: f32 = 26.0;
pub(crate) const COMMAND_BAR_HEIGHT: f32 = 44.0;
/// Minimum finger-sized hit target on touch platforms, in logical points.
pub(crate) const TOUCH_TARGET: f32 = 36.0;
/// Touch toolbar: two [`TOUCH_TARGET`] rows, their spacing, and the panel margin.
pub(crate) const TOUCH_TOOLBAR_HEIGHT: f32 = 2.0 * TOUCH_TARGET + 16.0;
/// Touch side panels: wide enough for readable labels beside 36-point controls.
pub(crate) const TOUCH_SIDE_PANEL_WIDTH: f32 = 260.0;
/// Touch command strip: a [`TOUCH_TARGET`] input plus the panel margin.
pub(crate) const TOUCH_COMMAND_BAR_HEIGHT: f32 = TOUCH_TARGET + 8.0;
/// Collapsed touch rail: one target plus the card margins around it.
pub(crate) const TOUCH_SIDE_PANEL_RAIL_WIDTH: f32 = TOUCH_TARGET + 2.0 * SIDE_PANEL_MARGIN;
pub(crate) const MESSAGE_BAR_VERTICAL_PADDING: f32 = 8.0;
pub(crate) const LISP_DRAFT_DEBOUNCE_SECONDS: f64 = 0.3;
/// Opacity multiplier for hidden objects on the canvas.
pub(crate) const HIDDEN_OBJECT_OPACITY: f32 = 0.1;
/// Opacity multiplier for hidden objects while the show/hide tool is active.
pub(crate) const HIDDEN_OBJECT_TOOL_OPACITY: f32 = 0.25;

/// Opacity multiplier for hidden objects on one canvas view.
///
/// The show/hide tool keeps a strong ghost so hidden objects stay usable as
/// targets, and the Move tool ghosts only while the pointer is on the canvas.
pub(crate) fn hidden_ghost_opacity(tool: ActiveTool, cursor_world: Option<Vec2>) -> f32 {
    if tool == ActiveTool::Visibility {
        HIDDEN_OBJECT_TOOL_OPACITY
    } else if tool == ActiveTool::Move && cursor_world.is_some() {
        HIDDEN_OBJECT_OPACITY
    } else {
        0.0
    }
}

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

/// Semantic type of the transient message shown above the command bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MessageType {
    #[default]
    Info,
    Error,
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

/// Screen-space picking tolerances for canvas hit testing.
///
/// A finger needs a much larger target than a mouse, so the values are chosen
/// per platform and then passed down to the pure hit helpers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SelectionRadius {
    /// Minimum radius in logical pixels around a point marker.
    pub(crate) point_pixels: f32,
    /// Distance in logical pixels from a line, arc, or bounded track.
    pub(crate) line_pixels: f32,
}

impl SelectionRadius {
    /// Mouse-driven desktop picking.
    pub(crate) const DESKTOP: Self = Self {
        point_pixels: 15.0,
        line_pixels: 3.0,
    };

    /// Finger-driven touch picking.
    pub(crate) const TOUCH: Self = Self {
        point_pixels: 24.0,
        line_pixels: 12.0,
    };
}

impl Default for SelectionRadius {
    fn default() -> Self {
        Self::DESKTOP
    }
}

impl UiPlatform {
    /// UI mode selected for this build.
    pub(crate) const fn from_target() -> Self {
        Self {
            touch: cfg!(feature = "mobile"),
        }
    }

    /// Picking tolerances for this platform's pointer.
    pub(crate) const fn selection_radius(self) -> SelectionRadius {
        if self.touch {
            SelectionRadius::TOUCH
        } else {
            SelectionRadius::DESKTOP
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

    /// Width of a collapsed side panel rail.
    pub(crate) const fn side_panel_rail_width(self) -> f32 {
        if self.touch {
            TOUCH_SIDE_PANEL_RAIL_WIDTH
        } else {
            SIDE_PANEL_RAIL_WIDTH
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
/// The open projects and the panes showing them live in
/// [`GuiState::workspace`]. [`GuiState`] dereferences to the active
/// [`Document`], the one shown in the active pane, so per-document fields
/// (`project`, `history`, `selected`, ...) read and write it. There is no second
/// copy of them on [`GuiState`]; each pane keeps only its document id, view,
/// pointer state, and rectangle.
#[derive(Resource)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "GuiState collects independent UI toggles; they are separate flags, not one state machine."
)]
pub(crate) struct GuiState {
    /// Fluent messages for all user-facing GUI text.
    pub(crate) localization: Localization,
    /// Every open document and the panes showing them.
    pub(crate) workspace: Workspace,
    pub(crate) command: String,
    /// Export requested by the command bar for the current frame.
    pub(crate) export_request: Option<(crate::ExportFormat, crate::FileTarget)>,
    /// Touch export preview latched by the button where the press started.
    ///
    /// A finger can leave the entry while it is still held, especially when
    /// the menu scrolls. The originating format stays selected until release.
    pub(crate) export_preview: Option<crate::ExportFormat>,
    pub(crate) command_bar_visible: bool,
    pub(crate) command_bar_focus_requested: bool,
    /// Caret position to restore after a touch control edits the command.
    pub(crate) command_cursor_request: Option<usize>,
    pub(crate) command_history: Vec<String>,
    pub(crate) history_cursor: Option<usize>,
    /// Transient state of the command-bar completion popup.
    pub(crate) completion: CompletionUi,
    pub(crate) message: String,
    pub(crate) message_type: MessageType,
    pub(crate) algebra_width: f32,
    pub(crate) style_width: f32,
    /// Screen-space picking tolerances derived from [`UiPlatform`].
    pub(crate) selection_radius: SelectionRadius,
    /// Whether the algebra panel is folded into its narrow rail.
    pub(crate) algebra_collapsed: bool,
    /// Whether the style panel is folded into its narrow rail.
    pub(crate) style_collapsed: bool,
    /// Draft name for creating or renaming a style preset.
    pub(crate) style_preset_name: String,
    pub(crate) bottom_ui_height: f32,
    /// Horizontal scroll offset of the document tab strip.
    pub(crate) tab_scroll_offset: f32,
    /// Maximum tab-strip scroll offset measured in the previous frame.
    pub(crate) tab_scroll_limit: f32,
    /// Document whose tab was last kept in view.
    pub(crate) tab_scroll_target: Option<DocumentId>,
    /// Pointer gesture currently tracking a document tab.
    pub(crate) tab_drag: Option<crate::chrome::tabs::tab_drag::TabDrag>,
    /// Horizontal position of the toolbar's overflow viewport in logical pixels.
    pub(crate) toolbar_scroll_offset: f32,
    /// Whether the toolbar's content exceeded its viewport in the previous frame.
    pub(crate) toolbar_overflows: bool,
    /// The currently open product attribution dialog, if any.
    pub(crate) about_dialog: Option<AboutDialog>,
    pub(crate) etc_browser: crate::chrome::etc_browser::Browser,
    pub(crate) active_tool: ActiveTool,
    /// Touch-latched stand-ins for held modifier keys.
    pub(crate) modifier_latch: ModifierLatch,
    /// Kind recorded by the marking tool.
    pub(crate) mark_kind: MarkKind,
    pub(crate) regular_polygon_sides: u32,
    /// Editable decimal buffer for the regular-polygon side count.
    pub(crate) regular_polygon_sides_text: String,
    /// How the rotation tools derive their transform from clicked points.
    pub(crate) similarity_source: SimilaritySourceChoice,
    /// Inputs held while the unified polar tool asks for a conic mode.
    pub(crate) polar_conic_pending: Option<(Label, Label)>,
    /// Mode selected by the conic-to-conic polar dialog.
    pub(crate) polar_conic_mode: PolarConicMode,
    /// Deferred zoom or reset requested by the toolbar.
    pub(crate) view_request: Option<ViewRequest>,
    /// Pane owning a touch gesture that has no mouse-style press state.
    pub(crate) gesture_pane: Option<PaneSlot>,
    /// A dirty document whose tab close waits for Save, Discard or Cancel.
    pub(crate) close_prompt: Option<DocumentId>,
    /// Document that closes when its in-flight save succeeds.
    pub(crate) close_after_save: Option<DocumentId>,
}

impl Default for GuiState {
    fn default() -> Self {
        Self {
            localization: Localization::new(),
            workspace: Workspace::default(),
            command: String::new(),
            export_request: None,
            export_preview: None,
            command_bar_visible: false,
            command_bar_focus_requested: false,
            command_cursor_request: None,
            command_history: Vec::new(),
            history_cursor: None,
            completion: CompletionUi::default(),
            message: String::new(),
            message_type: MessageType::Info,
            algebra_width: SIDE_PANEL_WIDTH,
            style_width: SIDE_PANEL_WIDTH,
            selection_radius: SelectionRadius::default(),
            algebra_collapsed: false,
            style_collapsed: false,
            style_preset_name: String::new(),
            bottom_ui_height: 0.0,
            tab_scroll_offset: 0.0,
            tab_scroll_limit: 0.0,
            tab_scroll_target: None,
            tab_drag: None,
            toolbar_scroll_offset: 0.0,
            toolbar_overflows: false,
            about_dialog: None,
            etc_browser: crate::chrome::etc_browser::Browser::default(),
            active_tool: ActiveTool::default(),
            modifier_latch: ModifierLatch::default(),
            mark_kind: MarkKind::default(),
            regular_polygon_sides: 0,
            regular_polygon_sides_text: String::new(),
            similarity_source: SimilaritySourceChoice::default(),
            polar_conic_pending: None,
            polar_conic_mode: PolarConicMode::PolarLines,
            view_request: None,
            gesture_pane: None,
            close_prompt: None,
            close_after_save: None,
        }
    }
}

impl GuiState {
    pub(crate) fn with_system_locale() -> Self {
        Self {
            localization: Localization::system(),
            ..Self::default()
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

impl GuiState {
    pub(crate) fn set_message(&mut self, message_type: MessageType, message: String) {
        self.message_type = message_type;
        self.message = message;
    }

    pub(crate) fn set_info(&mut self, message: String) {
        self.set_message(MessageType::Info, message);
    }

    pub(crate) fn set_error(&mut self, message: String) {
        self.set_message(MessageType::Error, message);
    }

    pub(crate) fn text(&self, id: &str) -> String {
        self.localization.text(id)
    }

    pub(crate) fn text_args(&self, id: &str, values: &[(&str, String)]) -> String {
        self.localization.text_args(id, values)
    }

    pub(crate) fn error_detail(&self, error: &impl ToString) -> String {
        self.text_args("error-prefix", &[("error", error.to_string())])
    }

    pub(crate) fn tool_name(&self, tool: ActiveTool) -> String {
        self.localization.tool_name(tool)
    }

    pub(crate) fn tool_documentation(&self, tool: ActiveTool) -> String {
        self.localization.tool_documentation(tool)
    }

    pub(crate) fn localized_tool_hint(&self) -> String {
        self.localization.tool_hint(
            self.active_tool,
            self.tool_inputs.len(),
            self.similarity_source,
            self.tool_hint(),
        )
    }

    /// Pointer interaction state of the active pane.
    pub(crate) fn pointer(&self) -> &PanePointer {
        &self.workspace.panes().active().pointer
    }

    /// Mutable pointer interaction state of the active pane.
    pub(crate) fn pointer_mut(&mut self) -> &mut PanePointer {
        &mut self.workspace.panes_mut().active_mut().pointer
    }

    /// One pane, visible or not.
    pub(crate) fn pane(&self, slot: PaneSlot) -> &Pane {
        self.workspace.pane(slot)
    }

    /// The pane that drives the chrome, mutably.
    pub(crate) fn active_pane_mut(&mut self) -> &mut Pane {
        self.workspace.panes_mut().active_mut()
    }

    /// View of the active pane.
    pub(crate) fn view(&self) -> PaneView {
        self.workspace.panes().active().view
    }

    /// Replaces the active pane's view.
    pub(crate) fn set_view(&mut self, view: PaneView) {
        self.workspace.panes_mut().active_mut().view = view;
    }

    /// Whether the right pane is part of the canvas.
    pub(crate) fn right_pane_visible(&self) -> bool {
        self.workspace.panes().right_visible()
    }

    /// Shows or hides the right pane.
    pub(crate) fn set_right_pane_visible(&mut self, visible: bool) {
        self.workspace.panes_mut().set_right_visible(visible);
    }

    /// The pane that drives the chrome.
    pub(crate) fn active_slot(&self) -> PaneSlot {
        self.workspace.panes().active_slot()
    }

    /// The active pane's document and transient state as one paint scene.
    #[cfg(test)]
    pub(crate) fn scene(&self) -> CanvasScene<'_> {
        let pane = self.workspace.panes().active();
        CanvasScene::new(
            self.workspace.active(),
            &pane.pointer,
            self.active_tool,
            self.selection_radius,
        )
    }

    /// Makes one pane active.
    pub(crate) fn activate_pane(&mut self, slot: PaneSlot) {
        self.workspace.activate_pane(slot);
    }

    /// Width the algebra panel occupies, honoring its collapsed rail.
    pub(crate) fn algebra_panel_width(&self, platform: UiPlatform) -> f32 {
        effective_side_panel_width(
            self.algebra_collapsed,
            self.algebra_width,
            platform.side_panel_rail_width(),
        )
    }

    /// Width the style panel occupies, honoring its collapsed rail.
    pub(crate) fn style_panel_width(&self, platform: UiPlatform) -> f32 {
        effective_side_panel_width(
            self.style_collapsed,
            self.style_width,
            platform.side_panel_rail_width(),
        )
    }
}

/// Width one side panel occupies: its persisted card width or the rail.
pub(crate) const fn effective_side_panel_width(collapsed: bool, expanded: f32, rail: f32) -> f32 {
    if collapsed { rail } else { expanded }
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
        self.mark_pending = None;
        self.polar_conic_pending = None;
        self.set_info(self.localized_tool_hint());
    }

    /// Changes the active tool and drops latched modifiers that belonged to it.
    pub(crate) fn set_active_tool(&mut self, tool: ActiveTool) {
        self.active_tool = tool;
        self.modifier_latch.clear();
    }
}

/// One pane's document and transient canvas state, for painting and previews.
///
/// Dereferencing reaches the document's own state (project, selection, tool
/// inputs, evaluated snapshot); the extra fields are the pane's pointer state
/// and the globally active tool.
pub(crate) struct CanvasScene<'a> {
    pub(crate) document: &'a Document,
    pub(crate) hovered: &'a [Label],
    pub(crate) cursor_world: Option<Vec2>,
    pub(crate) marquee: Option<Marquee>,
    pub(crate) active_tool: ActiveTool,
    pub(crate) selection_radius: SelectionRadius,
}

impl<'a> CanvasScene<'a> {
    pub(crate) fn new(
        document: &'a Document,
        pointer: &'a PanePointer,
        active_tool: ActiveTool,
        selection_radius: SelectionRadius,
    ) -> Self {
        Self {
            document,
            hovered: &pointer.hovered,
            cursor_world: pointer.cursor_world,
            marquee: pointer.marquee,
            active_tool,
            selection_radius,
        }
    }

    /// Resolved style for painting, including the hidden-object ghost.
    pub(crate) fn display_style(&self, label: &Label) -> crate::geodesic_document::ObjectStyle {
        let mut style = self.base_style(label);
        if !self.project.is_visible(label) {
            style.opacity *= f64::from(self.hidden_ghost_opacity());
        }
        style
    }

    /// Project style of one object, before the hidden-object ghost.
    pub(crate) fn base_style(&self, label: &Label) -> crate::geodesic_document::ObjectStyle {
        crate::geodesic_document::effective_style(&self.project, label)
    }

    /// Opacity multiplier for hidden objects on this pane.
    pub(crate) fn hidden_ghost_opacity(&self) -> f32 {
        hidden_ghost_opacity(self.active_tool, self.cursor_world)
    }
}

impl std::ops::Deref for CanvasScene<'_> {
    type Target = Document;

    fn deref(&self) -> &Self::Target {
        self.document
    }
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
        match crate::geodesic_io::load(&self.lisp_draft.source) {
            Ok(project) => {
                self.project = project;
                self.clear_selection();
                self.history = History::default();
                self.clear_canvas_interaction();
                self.tool_inputs.clear();
                self.lisp_draft.state = LispDraftState::Clean;
                self.mark_edited();
                self.set_info(self.text("applied-lisp-draft"));
            }
            Err(error) => self.lisp_draft.state = LispDraftState::Invalid(error.to_string()),
        }
    }

    /// Replaces the active document's project and clears transient canvas state.
    #[cfg(test)]
    pub(crate) fn replace_project(&mut self, project: Project) {
        self.workspace.active_mut().replace_project(project);
        self.clear_canvas_interaction();
    }

    /// Opens a project into the workspace and shows its tab.
    pub(crate) fn open_document(
        &mut self,
        project: Project,
        name: String,
        location: crate::file_service::FileLocation,
        message: String,
    ) {
        self.workspace.open(project, name, location);
        self.clear_canvas_interaction();
        self.set_info(message);
    }

    /// Drops drag and context state from both panes after a document change.
    pub(crate) fn clear_canvas_interaction(&mut self) {
        for slot in PaneSlot::ALL {
            self.workspace.panes_mut().pane_mut(slot).pointer.clear();
        }
    }

    /// Whether an application dialog is open.
    pub(crate) fn has_open_dialog(&self) -> bool {
        self.about_dialog.is_some()
            || (self.active_tool == ActiveTool::RegularPolygon && self.tool_inputs.len() == 2)
            || (self.active_tool == ActiveTool::Polar && self.polar_conic_pending.is_some())
            || self.close_prompt.is_some()
    }

    /// Abandons unvalidated source and restores the canonical formal document.
    pub(crate) fn discard_lisp_draft(&mut self) {
        self.sync_lisp_draft();
        self.set_info(self.text("discarded-lisp-draft"));
    }
}

impl GuiState {
    /// Shows or hides an object and records the change as its own undo unit.
    pub(crate) fn toggle_visibility(&mut self, label: &Label) {
        if !self.project_is_editable() {
            self.set_error(self.text("resolve-visibility-draft"));
            return;
        }
        if self.project.construction.is_builtin(label) {
            self.set_error(self.text_args(
                "builtin-object-cannot-hide",
                &[("label", label.to_string())],
            ));
            return;
        }
        self.record_style_edit(false);
        let visible = self.project.is_visible(label);
        self.project.set_visible(label, !visible);
        self.set_info(self.text_args(
            if visible {
                "hid-object"
            } else {
                "showed-object"
            },
            &[("label", label.to_string())],
        ));
        self.sync_lisp_draft();
    }

    /// Replaces the canvas display settings and records them in the draft.
    ///
    /// View settings are not part of the undo history; they are persisted with
    /// the project but never change the construction.
    pub(crate) fn set_canvas(&mut self, canvas: crate::geodesic_document::CanvasSettings) {
        if !self.project_is_editable() {
            self.set_error(self.text("resolve-view-draft"));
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
    #[cfg(test)]
    pub(crate) fn display_style(&self, label: &Label) -> crate::geodesic_document::ObjectStyle {
        let mut style = self.base_style(label);
        if !self.project.is_visible(label) {
            style.opacity *= f64::from(self.hidden_ghost_opacity());
        }
        style
    }

    /// Effective style before the canvas-only hidden-object ghost.
    #[cfg(test)]
    pub(crate) fn base_style(&self, label: &Label) -> crate::geodesic_document::ObjectStyle {
        crate::geodesic_document::effective_style(&self.project, label)
    }

    /// Opacity multiplier for hidden objects on the canvas.
    ///
    /// The show/hide tool keeps a strong ghost so hidden objects stay usable as
    /// targets, and the Move tool ghosts only while the pointer is on the
    /// canvas. Every other tool leaves hidden objects invisible; the trimmed
    /// continuation of a line has its own minimum reveal.
    #[cfg(test)]
    pub(crate) fn hidden_ghost_opacity(&self) -> f32 {
        hidden_ghost_opacity(self.active_tool, self.pointer().cursor_world)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ActiveTool, GuiState, InputModifiers, ModifierLatch, SIDE_PANEL_WIDTH, UiPlatform,
        effective_side_panel_width,
    };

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

        state.mark_clean();
        assert!(!state.is_dirty());

        // An edit made after the save started is not covered by its outcome.
        let revision = state.edit_revision;
        state.sync_lisp_draft();
        state.persisted_revision = revision;
        assert!(state.is_dirty());

        // A failed save leaves the document dirty for the next attempt.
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

    #[test]
    fn side_panels_start_expanded_and_collapse_without_losing_their_width() {
        let desktop = UiPlatform { touch: false };
        let touch = UiPlatform { touch: true };
        let mut state = GuiState::default();
        assert!(!state.algebra_collapsed);
        assert!(!state.style_collapsed);
        assert_eq!(state.algebra_panel_width(desktop), SIDE_PANEL_WIDTH);
        assert_eq!(state.style_panel_width(desktop), SIDE_PANEL_WIDTH);

        state.algebra_collapsed = true;
        state.style_collapsed = true;
        assert_eq!(
            state.algebra_panel_width(desktop),
            desktop.side_panel_rail_width(),
        );
        assert_eq!(
            state.style_panel_width(touch),
            touch.side_panel_rail_width(),
        );
        // The persisted card widths survive the rail.
        assert_eq!(state.algebra_width, SIDE_PANEL_WIDTH);
        assert_eq!(state.style_width, SIDE_PANEL_WIDTH);

        state.algebra_collapsed = false;
        state.style_collapsed = false;
        assert_eq!(state.algebra_panel_width(touch), SIDE_PANEL_WIDTH);
        assert_eq!(state.style_panel_width(touch), SIDE_PANEL_WIDTH);
    }

    #[test]
    fn a_collapsed_rail_is_a_fraction_of_the_card_on_every_platform() {
        for platform in [UiPlatform { touch: false }, UiPlatform { touch: true }] {
            let rail = platform.side_panel_rail_width();
            assert!(rail > 0.0);
            assert!(rail < platform.side_panel_width());
            assert_eq!(effective_side_panel_width(false, 220.0, rail), 220.0);
            assert_eq!(effective_side_panel_width(true, 220.0, rail), rail);
        }
    }
}
