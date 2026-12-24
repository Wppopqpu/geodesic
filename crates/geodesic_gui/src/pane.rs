//! Fixed left/right canvas panes: document assignment, independent views, and
//! the pointer interaction state each pane owns.
//!
//! Panes are part of the workspace because a tab click assigns the clicked
//! document to the active pane. Views are independent even when both panes show
//! the same document: only the document's own state is shared by [`DocumentId`].

use crate::geodesic_core::{Label, ProjectiveLine, ProjectivePoint};
use bevy::math::{Rect, Vec2};

use crate::workspace::DocumentId;

/// Which half of the fixed two-pane split a pane occupies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum PaneSlot {
    #[default]
    Left,
    Right,
}

impl PaneSlot {
    pub(crate) const ALL: [Self; 2] = [Self::Left, Self::Right];

    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Left => 0,
            Self::Right => 1,
        }
    }
}

/// Camera state of one pane.
///
/// The translation is the world position at the pane center and the scale is
/// world units per logical pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PaneView {
    pub(crate) translation: Vec2,
    pub(crate) scale: f32,
}

impl Default for PaneView {
    fn default() -> Self {
        Self {
            translation: Vec2::ZERO,
            #[allow(
                clippy::cast_possible_truncation,
                reason = "The camera projection stores the shared view constant as f32."
            )]
            scale: crate::geodesic_presentation::NORMAL_WORLD_PER_PIXEL as f32,
        }
    }
}

/// Pointer interaction state owned by one pane.
///
/// Only the pane under the pointer receives new input, but a gesture keeps its
/// pane until the button or finger is released, so both panes keep their own
/// transient state.
#[derive(Default)]
pub(crate) struct PanePointer {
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
}

impl PanePointer {
    /// Drops every transient interaction, for example when the document changes.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether a press or touch gesture is still in progress in this pane.
    pub(crate) fn has_gesture(&self) -> bool {
        self.dragging.is_some()
            || self.pan_cursor.is_some()
            || self.middle_pan_cursor.is_some()
            || self.marquee.is_some()
    }
}

/// One canvas pane: the document it shows, its own view, pointer state, and
/// rectangle in logical window pixels.
pub(crate) struct Pane {
    pub(crate) document: DocumentId,
    pub(crate) view: PaneView,
    pub(crate) pointer: PanePointer,
    /// Area inside the window chrome, filled in by the canvas layout.
    pub(crate) rect: Rect,
}

impl Pane {
    fn new(document: DocumentId) -> Self {
        Self {
            document,
            view: PaneView::default(),
            pointer: PanePointer::default(),
            rect: Rect::default(),
        }
    }
}

/// The fixed two-pane split and which pane is active.
///
/// The right pane always exists; it is only hidden. The left pane is never
/// hidden, so the workspace always has at least one visible canvas.
pub(crate) struct PaneSet {
    panes: [Pane; 2],
    active: PaneSlot,
    right_visible: bool,
}

impl PaneSet {
    pub(crate) fn new(document: DocumentId) -> Self {
        Self {
            panes: [Pane::new(document), Pane::new(document)],
            active: PaneSlot::Left,
            right_visible: false,
        }
    }

    pub(crate) fn pane(&self, slot: PaneSlot) -> &Pane {
        &self.panes[slot.index()]
    }

    pub(crate) fn pane_mut(&mut self, slot: PaneSlot) -> &mut Pane {
        &mut self.panes[slot.index()]
    }

    pub(crate) fn active_slot(&self) -> PaneSlot {
        self.active
    }

    pub(crate) fn active(&self) -> &Pane {
        self.pane(self.active)
    }

    pub(crate) fn active_mut(&mut self) -> &mut Pane {
        self.pane_mut(self.active)
    }

    pub(crate) fn active_id(&self) -> DocumentId {
        self.active().document
    }

    /// Makes one pane active, keeping the active document in step.
    pub(crate) fn activate(&mut self, slot: PaneSlot) {
        self.active = slot;
    }

    /// Assigns a document to one pane.
    pub(crate) fn assign(&mut self, slot: PaneSlot, document: DocumentId) {
        self.pane_mut(slot).document = document;
    }

    /// Assigns a document to the active pane, as a tab click does.
    pub(crate) fn assign_active(&mut self, document: DocumentId) {
        self.assign(self.active, document);
    }

    /// Whether the right pane is part of the canvas.
    pub(crate) fn right_visible(&self) -> bool {
        self.right_visible
    }

    /// Shows or hides the right pane; hiding it activates the left one.
    pub(crate) fn set_right_visible(&mut self, visible: bool) {
        self.right_visible = visible;
        if !visible && self.active == PaneSlot::Right {
            self.active = PaneSlot::Left;
        }
    }

    /// Visible panes in left-to-right order.
    pub(crate) fn visible_slots(&self) -> impl Iterator<Item = PaneSlot> + '_ {
        PaneSlot::ALL
            .into_iter()
            .filter(move |slot| *slot == PaneSlot::Left || self.right_visible)
    }

    /// The pane owning an ongoing press or touch gesture.
    pub(crate) fn gesture_slot(&self) -> Option<PaneSlot> {
        self.visible_slots()
            .find(|slot| self.pane(*slot).pointer.has_gesture())
    }

    /// Points every pane showing `document` at `fallback` instead.
    pub(crate) fn replace_document(&mut self, document: DocumentId, fallback: DocumentId) {
        for pane in &mut self.panes {
            if pane.document == document {
                pane.document = fallback;
            }
        }
    }

    /// Stores one pane's canvas rectangle.
    pub(crate) fn set_rect(&mut self, slot: PaneSlot, rect: Rect) {
        self.pane_mut(slot).rect = rect;
    }
}

/// A canvas selection rectangle in pane-local pixels, with the origin at the
/// pane center and y pointing up.
#[derive(Clone, Copy, Debug, PartialEq)]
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
    /// Latest uncommitted construction carrying the drag's branch positions.
    pub(crate) preview_construction: Option<crate::geodesic_core::Construction>,
}

#[derive(Clone)]
pub(crate) enum DragTarget {
    Point(Label),
    ConstrainedPoint { label: Label, locus: Label },
    Line { label: Label, line: ProjectiveLine },
    Polygon { label: Label, origin: Vec2 },
}

#[derive(Clone, PartialEq)]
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
