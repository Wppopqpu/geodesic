use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::{Resource, Vec2};
use geodesic_core::{Construction, Label, ProjectiveLine, ProjectivePoint};
use geodesic_document::{MarkKey, MarkKind, Project, StyleBinding, StyleCategory};

pub(crate) const SIDE_PANEL_WIDTH: f32 = 220.0;
/// Two stacked rows: the menu row and the construction-tool row.
pub(crate) const TOOLBAR_HEIGHT: f32 = 64.0;
pub(crate) const COMMAND_BAR_HEIGHT: f32 = 44.0;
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

#[derive(Resource, Default)]
pub(crate) struct GuiState {
    pub(crate) project: Project,
    /// Display name of the persisted project, if it has been opened or saved.
    /// Platform backends own the real path or content URI behind it.
    pub(crate) document_name: Option<String>,
    /// Editable document text, separate from the validated formal project.
    pub(crate) lisp_draft: LispDraft,
    pub(crate) command: String,
    pub(crate) command_bar_visible: bool,
    pub(crate) command_bar_focus_requested: bool,
    pub(crate) command_history: Vec<String>,
    pub(crate) history_cursor: Option<usize>,
    /// Transient state of the command-bar completion popup.
    pub(crate) completion: CompletionUi,
    pub(crate) message: String,
    pub(crate) algebra_width: f32,
    pub(crate) style_width: f32,
    /// Draft name for creating or renaming a style preset.
    pub(crate) style_preset_name: String,
    pub(crate) selected: Option<Label>,
    /// Additional selected labels beyond the primary selection.
    pub(crate) extra_selected: BTreeSet<Label>,
    /// Last label clicked without a range modifier, used by shift-range selection.
    pub(crate) selection_anchor: Option<Label>,
    /// Objects under the cursor that the active tool could use next.
    pub(crate) hovered: Vec<Label>,
    /// Active selection rectangle while extending the selection on the canvas.
    pub(crate) marquee: Option<Marquee>,
    /// One linear undo and redo history across construction and style edits.
    pub(crate) history: History,
    pub(crate) context_menu: Option<CanvasContextMenu>,
    /// Canvas position where a potential context-menu click began.
    pub(crate) context_click_origin: Option<Vec2>,
    /// Press on an object, promoted to a real drag only after pointer movement.
    pub(crate) dragging: Option<DragGesture>,
    pub(crate) preview: Option<DragPreview>,
    /// Latest evaluated view with any drag preview applied, shared by the
    /// painter, captions, and panels so each frame evaluates it once.
    pub(crate) preview_snapshot: Option<geodesic_core::GeometrySnapshot>,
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
    pub(crate) tool_inputs: Vec<Label>,
    /// Kind recorded by the marking tool.
    pub(crate) mark_kind: MarkKind,
    /// First object chosen by the marking tool, awaiting its counterpart.
    pub(crate) mark_pending: Option<MarkPending>,
    /// Two chosen vertices while the regular-polygon dialog is open.
    pub(crate) regular_polygon_input: Option<(Label, Label)>,
    pub(crate) regular_polygon_sides: u32,
    /// How the rotation tools derive their transform from clicked points.
    pub(crate) similarity_source: SimilaritySourceChoice,
    /// Deferred zoom or reset requested by the toolbar.
    pub(crate) view_request: Option<ViewRequest>,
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

/// The first object of a mark, with the role chosen when it was clicked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MarkPending {
    pub(crate) label: Label,
    /// Whether the object was chosen as the point side. Alt-clicking a directed
    /// straight object selects it as its point at infinity.
    pub(crate) is_point: bool,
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

/// Text being edited in the project-data panel.
#[derive(Clone, Debug)]
pub(crate) struct LispDraft {
    pub(crate) source: String,
    pub(crate) state: LispDraftState,
}

impl Default for LispDraft {
    fn default() -> Self {
        Self {
            source: geodesic_io::save(&Project::default()),
            state: LispDraftState::Clean,
        }
    }
}

/// Validation status of [`LispDraft`].
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum LispDraftState {
    #[default]
    Clean,
    Pending {
        changed_at_seconds: f64,
    },
    Invalid(String),
}

impl GuiState {
    /// Whether tools may mutate the formal project.
    pub(crate) fn project_is_editable(&self) -> bool {
        matches!(self.lisp_draft.state, LispDraftState::Clean)
    }

    /// Starts debounce validation after a user changes the Lisp source.
    pub(crate) fn edit_lisp_draft(&mut self, changed_at_seconds: f64) {
        self.lisp_draft.state = LispDraftState::Pending { changed_at_seconds };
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
                "applied Lisp draft".clone_into(&mut self.message);
            }
            Err(error) => self.lisp_draft.state = LispDraftState::Invalid(error.to_string()),
        }
    }

    /// Replaces the formal project and makes its canonical serialization the draft.
    pub(crate) fn replace_project(&mut self, project: Project) {
        self.project = project;
        self.clear_selection();
        self.history = History::default();
        self.context_menu = None;
        self.context_click_origin = None;
        self.dragging = None;
        self.preview = None;
        self.tool_inputs.clear();
        self.regular_polygon_input = None;
        self.sync_lisp_draft();
    }

    /// Updates the draft after a canvas, style, or command-bar mutation.
    pub(crate) fn sync_lisp_draft(&mut self) {
        self.lisp_draft.source = geodesic_io::save(&self.project);
        self.lisp_draft.state = LispDraftState::Clean;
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

/// A compact construction-tool state. Each completed tool submits one `GeoCommand`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ActiveTool {
    /// Select and move free objects.
    #[default]
    Move,
    /// Create a free point at the cursor.
    Point,
    /// Create a movable point constrained to a line, segment, or ray.
    PointOnLocus,
    /// Create an infinite line through two points.
    Line,
    /// Create an intersection of two supported loci.
    Intersection,
    /// Select two points to create a segment.
    Segment,
    /// Select an origin and a direction point.
    Ray,
    /// Select a tail and a head point.
    Vector,
    /// Construct a parallel through a point from a supporting line.
    Parallel,
    /// Construct a perpendicular through a point from a supporting line.
    Perpendicular,
    /// Select two points for their midpoint, or a conic for its center.
    Midpoint,
    /// Select two points to create their perpendicular bisector.
    PerpendicularBisector,
    /// Select three points in first-vertex-second order.
    AngleBisector,
    /// Select a center and a point on the circle.
    CircleCenterPoint,
    /// Select three points on a circle.
    CircleThreePoints,
    /// Select five points for a conic.
    ConicFivePoints,
    /// Select two foci and a point for an ellipse.
    Ellipse,
    /// Select two foci and a point for a hyperbola.
    Hyperbola,
    /// Select a focus and a directrix for a parabola.
    Parabola,
    /// Select a center and two points defining a counterclockwise arc.
    CircularArc,
    /// Select a center and two points defining a filled sector.
    CircularSector,
    /// Select the endpoints of a semicircle.
    Semicircle,
    /// Select vertices and close the region by selecting the first vertex again.
    FilledPolygon,
    /// Select the first side and enter the number of vertices.
    RegularPolygon,
    /// Reflect an object across a line.
    ReflectLine,
    /// Reflect an object across a point.
    ReflectPoint,
    /// Translate an object from one point to another.
    Translate,
    /// Rotate an object around a center.
    Rotate,
    /// Scale an object around a center.
    Dilate,
    /// Measure the area of a filled polygon.
    PolygonArea,
    /// Record point-trajectory incidences on the canvas.
    Mark,
    /// Show or hide objects by clicking them.
    Visibility,
}

impl ActiveTool {
    pub(crate) const ALL: [Self; 32] = [
        Self::Move,
        Self::Point,
        Self::PointOnLocus,
        Self::Line,
        Self::Intersection,
        Self::Segment,
        Self::Ray,
        Self::Vector,
        Self::Parallel,
        Self::Perpendicular,
        Self::Midpoint,
        Self::PerpendicularBisector,
        Self::AngleBisector,
        Self::CircleCenterPoint,
        Self::CircleThreePoints,
        Self::ConicFivePoints,
        Self::Ellipse,
        Self::Hyperbola,
        Self::Parabola,
        Self::CircularArc,
        Self::CircularSector,
        Self::Semicircle,
        Self::FilledPolygon,
        Self::RegularPolygon,
        Self::ReflectLine,
        Self::ReflectPoint,
        Self::Translate,
        Self::Rotate,
        Self::Dilate,
        Self::PolygonArea,
        Self::Mark,
        Self::Visibility,
    ];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Move => "Move",
            Self::Point => "Point",
            Self::PointOnLocus => "Point on object",
            Self::Line => "Line",
            Self::Intersection => "Intersect",
            Self::Segment => "Segment",
            Self::Ray => "Ray",
            Self::Vector => "Vector",
            Self::Parallel => "Parallel",
            Self::Perpendicular => "Perpendicular",
            Self::Midpoint => "Midpoint or center",
            Self::PerpendicularBisector => "Perp bisector",
            Self::AngleBisector => "Angle bisector",
            Self::CircleCenterPoint => "Circle",
            Self::CircleThreePoints => "Circle through 3 points",
            Self::ConicFivePoints => "Conic through 5 points",
            Self::Ellipse => "Ellipse",
            Self::Hyperbola => "Hyperbola",
            Self::Parabola => "Parabola",
            Self::CircularArc => "Circular arc",
            Self::CircularSector => "Circular sector",
            Self::Semicircle => "Semicircle",
            Self::FilledPolygon => "Polygon",
            Self::RegularPolygon => "Regular polygon",
            Self::ReflectLine => "Reflect about line",
            Self::ReflectPoint => "Reflect about point",
            Self::Translate => "Translate",
            Self::Rotate => "Rotate",
            Self::Dilate => "Dilate",
            Self::PolygonArea => "Area",
            Self::Mark => "Mark",
            Self::Visibility => "Show/Hide",
        }
    }

    /// One-line description of what the tool does, shown on hover.
    pub(crate) const fn documentation(self) -> &'static str {
        match self {
            Self::Move => "Select, drag, and marquee objects.",
            Self::Point => "Create a free point, a point on an object, or an intersection.",
            Self::PointOnLocus => "Attach a movable point to a line, segment, ray, or circle.",
            Self::Line => "Draw an infinite line through two points.",
            Self::Intersection => "Intersect two lines, segments, rays, or conics.",
            Self::Segment => "Join two points with a bounded segment.",
            Self::Ray => "Draw a ray from an origin through another point.",
            Self::Vector => "Draw a vector from a start to an end point.",
            Self::Parallel => "Draw the parallel to a line through a point.",
            Self::Perpendicular => "Draw the perpendicular to a line through a point.",
            Self::Midpoint => "Find the midpoint of two points or the center of a conic.",
            Self::PerpendicularBisector => "Draw the perpendicular bisector of two points.",
            Self::AngleBisector => "Bisect the angle at a vertex through two points.",
            Self::CircleCenterPoint => "Draw a circle from its center and a point on it.",
            Self::CircleThreePoints => "Draw the circle through three points.",
            Self::ConicFivePoints => "Draw the conic through five points.",
            Self::Ellipse => "Draw an ellipse from its foci and a point.",
            Self::Hyperbola => "Draw a hyperbola from its foci and a point.",
            Self::Parabola => "Draw a parabola from its focus and directrix.",
            Self::CircularArc => "Draw a counterclockwise arc from a center and two points.",
            Self::CircularSector => "Draw a filled sector from a center and two points.",
            Self::Semicircle => "Draw the semicircle on two endpoints.",
            Self::FilledPolygon => "Pick vertices and close at the first to fill a polygon.",
            Self::RegularPolygon => "Draw a regular polygon from one side and a vertex count.",
            Self::ReflectLine => "Reflect an object across a line.",
            Self::ReflectPoint => "Reflect an object across a point.",
            Self::Translate => "Translate an object from one point to another.",
            Self::Rotate => "Rotate an object around a center or between two point pairs.",
            Self::Dilate => "Scale an object around a center from one point to its image.",
            Self::PolygonArea => "Measure the area of a filled polygon.",
            Self::Mark => "Mark the incidences between a point and a trajectory.",
            Self::Visibility => "Show or hide objects by clicking them.",
        }
    }

    #[allow(
        clippy::match_same_arms,
        reason = "Transform tools share counts with unrelated tools by coincidence."
    )]
    pub(crate) const fn input_count(self) -> usize {
        match self {
            Self::Move | Self::Point | Self::FilledPolygon | Self::Mark | Self::Visibility => 0,
            Self::PointOnLocus | Self::PolygonArea => 1,
            Self::Line
            | Self::Intersection
            | Self::Segment
            | Self::Ray
            | Self::Vector
            | Self::Parallel
            | Self::Perpendicular
            | Self::Midpoint
            | Self::PerpendicularBisector
            | Self::CircleCenterPoint
            | Self::Semicircle
            | Self::Parabola
            | Self::RegularPolygon => 2,
            Self::ReflectLine | Self::ReflectPoint => 2,
            Self::Translate => 3,
            Self::Rotate | Self::Dilate => 4,
            Self::AngleBisector
            | Self::CircleThreePoints
            | Self::Ellipse
            | Self::Hyperbola
            | Self::CircularArc
            | Self::CircularSector => 3,
            Self::ConicFivePoints => 5,
        }
    }

    /// Whether this tool builds a transformed image of another object.
    pub(crate) const fn is_transform(self) -> bool {
        matches!(
            self,
            Self::ReflectLine | Self::ReflectPoint | Self::Translate | Self::Rotate | Self::Dilate,
        )
    }

    #[allow(
        clippy::match_same_arms,
        reason = "Several tools reuse a prefix-like word while remaining distinct tools."
    )]
    /// What the user should select next, for the given zero-based input step.
    ///
    /// Every tool has a step-specific hint; a step past the last input keeps
    /// the final hint instead of panicking.
    #[allow(
        clippy::match_same_arms,
        clippy::too_many_lines,
        reason = "Every tool's hints stay in one exhaustive dispatch so none can be forgotten."
    )]
    pub(crate) const fn input_hint(
        self,
        step: usize,
        similarity: SimilaritySourceChoice,
    ) -> &'static str {
        match self {
            Self::Move => "select and drag free objects",
            Self::Point => "click the canvas to create a point",
            Self::PointOnLocus => "select a line, segment, ray, or circle",
            Self::Line => match step {
                0 => "select the first point",
                _ => "select the second point",
            },
            Self::Intersection => match step {
                0 => "select the first object",
                _ => "select the second object",
            },
            Self::Segment => match step {
                0 => "select the start point",
                _ => "select the end point",
            },
            Self::Ray => match step {
                0 => "select the origin point",
                _ => "select a point the ray passes through",
            },
            Self::Vector => match step {
                0 => "select the start point",
                _ => "select the end point",
            },
            Self::Parallel | Self::Perpendicular => match step {
                0 => "select a point",
                _ => "select a line, segment, or ray",
            },
            Self::Midpoint => match step {
                0 => "select two points or a conic",
                _ => "select the second point",
            },
            Self::PerpendicularBisector => match step {
                0 => "select the first point",
                _ => "select the second point",
            },
            Self::AngleBisector => match step {
                0 => "select the first point",
                1 => "select the vertex",
                _ => "select the second point",
            },
            Self::CircleCenterPoint => match step {
                0 => "select the center",
                _ => "select a point on the circle",
            },
            Self::CircleThreePoints => match step {
                0 => "select the first point",
                1 => "select the second point",
                _ => "select the third point",
            },
            Self::ConicFivePoints => match step {
                0 => "select the first of five points",
                1 => "select the second of five points",
                2 => "select the third of five points",
                3 => "select the fourth of five points",
                _ => "select the fifth of five points",
            },
            Self::Ellipse => match step {
                0 => "select the first focus",
                1 => "select the second focus",
                _ => "select a point on the ellipse",
            },
            Self::Hyperbola => match step {
                0 => "select the first focus",
                1 => "select the second focus",
                _ => "select a point on the hyperbola",
            },
            Self::Parabola => match step {
                0 => "select the focus",
                _ => "select the directrix line",
            },
            Self::CircularArc | Self::CircularSector => match step {
                0 => "select the center",
                1 => "select the start point",
                _ => "select the end point",
            },
            Self::Semicircle => match step {
                0 => "select the first endpoint",
                _ => "select the second endpoint",
            },
            Self::FilledPolygon => "select vertices; close at the first vertex",
            Self::RegularPolygon => match step {
                0 => "select the first vertex",
                _ => "select the second vertex",
            },
            Self::ReflectLine => match step {
                0 => "select an object to reflect",
                _ => "select the mirror line",
            },
            Self::ReflectPoint => match step {
                0 => "select an object to reflect",
                _ => "select the center point",
            },
            Self::Translate => match step {
                0 => "select an object to translate",
                1 => "select the start point of the translation",
                _ => "select the end point of the translation",
            },
            Self::Rotate => match (similarity, step) {
                (SimilaritySourceChoice::CenterPair, 0) => "select an object to rotate",
                (SimilaritySourceChoice::CenterPair, 1) => "select the center of rotation",
                (SimilaritySourceChoice::CenterPair, 2) => "select a source point",
                (SimilaritySourceChoice::CenterPair, _) => "select its image point",
                (SimilaritySourceChoice::TwoPairs, 0) => "select an object to rotate",
                (SimilaritySourceChoice::TwoPairs, 1) => "select the first source point",
                (SimilaritySourceChoice::TwoPairs, 2) => "select its image point",
                (SimilaritySourceChoice::TwoPairs, 3) => "select the second source point",
                (SimilaritySourceChoice::TwoPairs, _) => "select its image point",
            },
            Self::Dilate => match step {
                0 => "select an object to dilate",
                1 => "select the center of the dilation",
                2 => "select a source point",
                _ => "select its image point",
            },
            Self::PolygonArea => "select a filled polygon",
            Self::Mark => "click a point and a trajectory to mark their incidence",
            Self::Visibility => "click objects to show or hide them",
        }
    }

    pub(crate) const fn label_prefix(self) -> &'static str {
        match self {
            Self::Move | Self::Point => "point",
            Self::PointOnLocus => "point_on_locus",
            Self::Line => "line",
            Self::Intersection => "intersection",
            Self::Segment => "segment",
            Self::Ray => "ray",
            Self::Vector => "vector",
            Self::Parallel => "parallel",
            Self::Perpendicular => "perpendicular",
            Self::Midpoint => "midpoint",
            Self::PerpendicularBisector => "perpendicular_bisector",
            Self::AngleBisector => "angle_bisector",
            Self::CircleCenterPoint => "circle",
            Self::CircleThreePoints => "circle_three_points",
            Self::ConicFivePoints => "conic",
            Self::Ellipse => "ellipse",
            Self::Hyperbola => "hyperbola",
            Self::Parabola => "parabola",
            Self::CircularArc => "circular_arc",
            Self::CircularSector => "circular_sector",
            Self::Semicircle => "semicircle",
            Self::FilledPolygon => "polygon",
            Self::RegularPolygon => "regular_polygon",
            Self::ReflectLine => "reflected_line",
            Self::ReflectPoint => "reflected_point",
            Self::Translate => "translated",
            Self::Rotate => "rotated",
            Self::Dilate => "dilated",
            Self::PolygonArea => "area",
            Self::Mark => "mark",
            Self::Visibility => "visibility",
        }
    }
}

impl GuiState {
    /// How many times an object was chosen as input of the active tool.
    ///
    /// Each occurrence earns its own highlight ring on the canvas.
    pub(crate) fn input_ring_count(&self, label: &Label) -> usize {
        self.tool_inputs
            .iter()
            .filter(|input| *input == label)
            .count()
    }

    /// Whether a label belongs to the current selection.
    pub(crate) fn is_selected(&self, label: &Label) -> bool {
        self.selected.as_ref() == Some(label) || self.extra_selected.contains(label)
    }

    /// Returns every selected label, with the primary selection last.
    pub(crate) fn selection(&self) -> Vec<Label> {
        let mut selection: Vec<_> = self.extra_selected.iter().cloned().collect();
        if let Some(primary) = &self.selected {
            selection.push(primary.clone());
        }
        selection
    }

    /// Replaces the selection with one label.
    pub(crate) fn select_only(&mut self, label: Label) {
        self.selection_anchor = Some(label.clone());
        self.selected = Some(label);
        self.extra_selected.clear();
    }

    /// Replaces the selection with many labels, keeping the first as primary.
    pub(crate) fn select_many(&mut self, labels: impl IntoIterator<Item = Label>) {
        let mut labels = labels.into_iter();
        self.selected = labels.next();
        self.extra_selected = labels.collect();
        self.selection_anchor = self.selected.clone();
    }

    /// Adds or removes a label, keeping the primary selection when possible.
    pub(crate) fn toggle_selected(&mut self, label: Label) {
        if self.selected.as_ref() == Some(&label) {
            self.selected = self.extra_selected.pop_first();
        } else if !self.extra_selected.remove(&label) {
            if self.selected.is_none() {
                self.selected = Some(label.clone());
            } else {
                self.extra_selected.insert(label.clone());
            }
        }
        self.selection_anchor = Some(label);
    }

    /// Selects the contiguous range between the anchor and `label` in `order`.
    pub(crate) fn select_range(&mut self, order: &[Label], label: &Label) {
        let start = self
            .selection_anchor
            .as_ref()
            .and_then(|anchor| order.iter().position(|candidate| candidate == anchor));
        let end = order.iter().position(|candidate| candidate == label);
        let (Some(start), Some(end)) = (start, end) else {
            self.select_only(label.clone());
            return;
        };
        let (low, high) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        self.selected = Some(label.clone());
        self.extra_selected = order[low..=high]
            .iter()
            .filter(|candidate| *candidate != label)
            .cloned()
            .collect();
    }

    /// Clears every selected label.
    pub(crate) fn clear_selection(&mut self) {
        self.selected = None;
        self.extra_selected.clear();
        self.selection_anchor = None;
    }
}

impl GuiState {
    /// Records the document maps before an edit; `coalesce` joins an ongoing drag.
    pub(crate) fn record_style_edit(&mut self, coalesce: bool) {
        let snapshot = DocumentSnapshot::capture(&self.project);
        self.history
            .record_document(&mut self.project.construction, snapshot, coalesce);
    }

    /// Applies a mark edit and records it as its own undo unit.
    pub(crate) fn edit_mark(
        &mut self,
        command: geodesic_document::MarkCommand,
    ) -> Result<(), geodesic_document::MarkError> {
        let before = DocumentSnapshot::capture(&self.project);
        geodesic_document::apply_mark_command(&mut self.project, command)?;
        self.history
            .record_document(&mut self.project.construction, before, false);
        self.sync_lisp_draft();
        Ok(())
    }

    /// Ends the current style interaction so the next change is a new unit.
    pub(crate) fn finish_style_edit(&mut self) {
        self.history.finish_interaction();
    }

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
    /// A construction tool keeps a 10% ghost visible even without a pointer so
    /// hidden objects remain usable as targets. The show/hide tool keeps its
    /// stronger ghost, and the Move tool ghosts only while the pointer is on
    /// the canvas.
    pub(crate) fn hidden_ghost_opacity(&self) -> f32 {
        if self.active_tool == ActiveTool::Visibility {
            HIDDEN_OBJECT_TOOL_OPACITY
        } else if self.active_tool != ActiveTool::Move || self.cursor_world.is_some() {
            HIDDEN_OBJECT_OPACITY
        } else {
            0.0
        }
    }

    /// Returns whether the shared history has an action to undo.
    pub(crate) fn can_undo(&self) -> bool {
        self.history.can_undo(&self.project.construction)
    }

    /// Returns whether the shared history has an action to redo.
    pub(crate) fn can_redo(&self) -> bool {
        self.history.can_redo(&self.project.construction)
    }

    /// Undoes the most recent construction or style action.
    pub(crate) fn undo_last(&mut self) -> bool {
        let undone = self.history.undo(&mut self.project);
        if undone {
            self.sync_lisp_draft();
        }
        undone
    }

    /// Redoes the most recently undone construction or style action.
    pub(crate) fn redo_last(&mut self) -> bool {
        let redone = self.history.redo(&mut self.project);
        if redone {
            self.sync_lisp_draft();
        }
        redone
    }
}

/// Project document maps captured for one undo unit.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DocumentSnapshot {
    object_styles: BTreeMap<Label, StyleBinding>,
    style_presets: BTreeMap<Label, StyleBinding>,
    category_presets: BTreeMap<StyleCategory, Label>,
    captions: BTreeMap<Label, String>,
    marks: BTreeMap<MarkKey, MarkKind>,
    hidden: BTreeSet<Label>,
}

impl DocumentSnapshot {
    fn capture(project: &Project) -> Self {
        Self {
            object_styles: project.object_styles.clone(),
            style_presets: project.style_presets.clone(),
            category_presets: project.category_presets.clone(),
            captions: project.captions.clone(),
            marks: project.marks.clone(),
            hidden: project.hidden.clone(),
        }
    }

    fn restore(self, project: &mut Project) {
        project.object_styles = self.object_styles;
        project.style_presets = self.style_presets;
        project.category_presets = self.category_presets;
        project.captions = self.captions;
        project.marks = self.marks;
        project.hidden = self.hidden;
    }
}

/// One entry in the shared undo history.
enum HistoryEntry {
    /// A construction command tracked by the construction's own history.
    Construction,
    /// A document edit with the maps before and after it.
    DocumentEdit {
        before: Box<DocumentSnapshot>,
        after: Box<DocumentSnapshot>,
    },
}

/// One linear undo and redo history across construction and style edits.
///
/// Construction commands stay in the construction's own stacks; this history
/// records a marker per command and reconciles the markers with the
/// construction's undo depth when it synchronizes.
///
/// One interaction is one unit: a whole slider drag coalesces into a single
/// entry even though it produces changes on many frames.
#[derive(Default)]
pub(crate) struct History {
    entries: Vec<HistoryEntry>,
    /// Number of applied entries; later entries are redoable.
    position: usize,
    /// Further style changes join the same unit until the interaction ends.
    open: bool,
}

impl History {
    fn tracked_construction(&self) -> usize {
        self.entries[..self.position]
            .iter()
            .filter(|entry| matches!(entry, HistoryEntry::Construction))
            .count()
    }

    /// Pulls construction commands applied since the last synchronization in.
    fn sync(&mut self, construction: &mut Construction) {
        let depth = construction.undo_len();
        let tracked = self.tracked_construction();
        if depth > tracked {
            self.entries.truncate(self.position);
            for _ in tracked..depth {
                self.entries.push(HistoryEntry::Construction);
            }
            self.position = self.entries.len();
            construction.discard_redo();
            self.open = false;
        }
    }

    fn can_undo(&self, construction: &Construction) -> bool {
        self.position > 0 || construction.undo_len() > self.tracked_construction()
    }

    fn can_redo(&self, construction: &Construction) -> bool {
        construction.undo_len() == self.tracked_construction() && self.position < self.entries.len()
    }

    fn record_document(
        &mut self,
        construction: &mut Construction,
        snapshot: DocumentSnapshot,
        coalesce: bool,
    ) {
        self.sync(construction);
        if coalesce && self.open {
            return;
        }
        self.entries.truncate(self.position);
        construction.discard_redo();
        self.entries.push(HistoryEntry::DocumentEdit {
            before: Box::new(snapshot.clone()),
            after: Box::new(snapshot),
        });
        self.position = self.entries.len();
        self.open = coalesce;
    }

    fn finish_interaction(&mut self) {
        self.open = false;
    }

    fn undo(&mut self, project: &mut Project) -> bool {
        self.sync(&mut project.construction);
        let Some(index) = self.position.checked_sub(1) else {
            return false;
        };
        match &mut self.entries[index] {
            HistoryEntry::Construction => {
                if project.construction.undo().is_err() {
                    return false;
                }
            }
            HistoryEntry::DocumentEdit { before, after } => {
                **after = DocumentSnapshot::capture(project);
                before.as_ref().clone().restore(project);
            }
        }
        self.position = index;
        self.open = false;
        true
    }

    fn redo(&mut self, project: &mut Project) -> bool {
        self.sync(&mut project.construction);
        let Some(entry) = self.entries.get(self.position) else {
            return false;
        };
        match entry {
            HistoryEntry::Construction => {
                if project.construction.redo().is_err() {
                    return false;
                }
            }
            HistoryEntry::DocumentEdit { after, .. } => after.as_ref().clone().restore(project),
        }
        self.position += 1;
        true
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
