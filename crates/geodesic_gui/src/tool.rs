//! Construction tool definitions and their shared metadata.

use crate::state::SimilaritySourceChoice;

#[derive(Clone, Copy)]
struct ToolHint {
    id: &'static str,
    fallback: &'static str,
}

const fn hint(id: &'static str, fallback: &'static str) -> ToolHint {
    ToolHint { id, fallback }
}

#[derive(Clone, Copy)]
enum Hints {
    Sequence(&'static [ToolHint]),
    Rotation {
        center_pair: &'static [ToolHint],
        two_pairs: &'static [ToolHint],
    },
}

impl Hints {
    fn at(self, step: usize, similarity: SimilaritySourceChoice) -> ToolHint {
        let hints = match self {
            Self::Sequence(hints) => hints,
            Self::Rotation {
                center_pair,
                two_pairs,
            } => match similarity {
                SimilaritySourceChoice::CenterPair => center_pair,
                SimilaritySourceChoice::TwoPairs => two_pairs,
            },
        };
        hints
            .get(step)
            .or_else(|| hints.last())
            .copied()
            .unwrap_or(hint("", ""))
    }
}

const MOVE_HINT: &[ToolHint] = &[hint("hint-move", "select and drag free objects")];
const POINT_HINT: &[ToolHint] = &[hint("hint-point", "click the canvas to create a point")];
const LOCUS_HINT: &[ToolHint] = &[hint(
    "hint-point-on-object",
    "select a line, segment, ray, or circle",
)];
const VERTEX_HINTS: &[ToolHint] = &[
    hint("hint-vertex-a", "select vertex A"),
    hint("hint-vertex-b", "select vertex B"),
    hint("hint-vertex-c", "select vertex C"),
];
const TWO_POINT_HINTS: &[ToolHint] = &[
    hint("hint-first-point", "select the first point"),
    hint("hint-second-point", "select the second point"),
];
const THREE_POINT_HINTS: &[ToolHint] = &[
    hint("hint-first-point", "select the first point"),
    hint("hint-second-point", "select the second point"),
    hint("hint-third-point", "select the third point"),
];
const OBJECT_HINTS: &[ToolHint] = &[
    hint("hint-first-object", "select the first object"),
    hint("hint-second-object", "select the second object"),
];
const TANGENT_HINTS: &[ToolHint] = &[
    hint("hint-tangent-first", "select a point or conic"),
    hint("hint-tangent-second", "select the second object"),
];
const POLAR_HINTS: &[ToolHint] = &[
    hint(
        "hint-polar-first",
        "select a point, line, segment, ray, or conic",
    ),
    hint("hint-polar-second", "select a conic"),
];
const START_END_HINTS: &[ToolHint] = &[
    hint("hint-start-point", "select the start point"),
    hint("hint-end-point", "select the end point"),
];
const RAY_HINTS: &[ToolHint] = &[
    hint("hint-ray-origin", "select the origin point"),
    hint("hint-ray-through", "select a point the ray passes through"),
];
const POINT_LINE_HINTS: &[ToolHint] = &[
    hint("hint-select-point-only", "select a point"),
    hint("hint-select-line", "select a line, segment, or ray"),
];
const MIDPOINT_HINTS: &[ToolHint] = &[
    hint("hint-midpoint-first", "select two points or a conic"),
    hint("hint-select-second-point", "select the second point"),
];
const ANGLE_HINTS: &[ToolHint] = &[
    hint("hint-first-point", "select the first point"),
    hint("hint-vertex", "select the vertex"),
    hint("hint-second-point", "select the second point"),
];
const CIRCLE_HINTS: &[ToolHint] = &[
    hint("hint-select-center", "select the center"),
    hint("hint-circle-point", "select a point on the circle"),
];
const DIAMETER_HINTS: &[ToolHint] = &[
    hint("hint-diameter-first", "select one end of the diameter"),
    hint("hint-diameter-second", "select the other end"),
];
const CONIC_HINTS: &[ToolHint] = &[
    hint("hint-conic-first", "select the first of five points"),
    hint("hint-conic-second", "select the second of five points"),
    hint("hint-conic-third", "select the third of five points"),
    hint("hint-conic-fourth", "select the fourth of five points"),
    hint("hint-conic-fifth", "select the fifth of five points"),
];
const ELLIPSE_HINTS: &[ToolHint] = &[
    hint("hint-first-focus", "select the first focus"),
    hint("hint-second-focus", "select the second focus"),
    hint("hint-ellipse-point", "select a point on the ellipse"),
];
const HYPERBOLA_HINTS: &[ToolHint] = &[
    hint("hint-first-focus", "select the first focus"),
    hint("hint-second-focus", "select the second focus"),
    hint("hint-hyperbola-point", "select a point on the hyperbola"),
];
const PARABOLA_HINTS: &[ToolHint] = &[
    hint("hint-focus", "select the focus"),
    hint("hint-directrix", "select the directrix line"),
];
const ARC_HINTS: &[ToolHint] = &[
    hint("hint-select-center", "select the center"),
    hint("hint-start-point", "select the start point"),
    hint("hint-end-point", "select the end point"),
];
const SEMICIRCLE_HINTS: &[ToolHint] = &[
    hint("hint-first-endpoint", "select the first endpoint"),
    hint("hint-second-endpoint", "select the second endpoint"),
];
const POLYGON_HINT: &[ToolHint] = &[hint(
    "hint-polygon",
    "select vertices; close at the first vertex",
)];
const REGULAR_POLYGON_HINTS: &[ToolHint] = &[
    hint("hint-first-vertex", "select the first vertex"),
    hint("hint-second-vertex", "select the second vertex"),
];
const REFLECT_LINE_HINTS: &[ToolHint] = &[
    hint("hint-reflect-object", "select an object to reflect"),
    hint("hint-mirror-line", "select the mirror line"),
];
const REFLECT_POINT_HINTS: &[ToolHint] = &[
    hint("hint-reflect-object", "select an object to reflect"),
    hint("hint-center-point", "select the center point"),
];
const TRANSLATE_HINTS: &[ToolHint] = &[
    hint("hint-translate-object", "select an object to translate"),
    hint(
        "hint-translation-start",
        "select the start point of the translation",
    ),
    hint(
        "hint-translation-end",
        "select the end point of the translation",
    ),
];
const ROTATE_CENTER_HINTS: &[ToolHint] = &[
    hint("hint-rotate-object", "select an object to rotate"),
    hint("hint-rotation-center", "select the center of rotation"),
    hint("hint-source-point", "select a source point"),
    hint("hint-image-point", "select its image point"),
];
const ROTATE_PAIRS_HINTS: &[ToolHint] = &[
    hint("hint-rotate-object", "select an object to rotate"),
    hint("hint-first-source-point", "select the first source point"),
    hint("hint-image-point", "select its image point"),
    hint("hint-second-source-point", "select the second source point"),
    hint("hint-image-point", "select its image point"),
];
const DILATE_HINTS: &[ToolHint] = &[
    hint("hint-dilate-object", "select an object to dilate"),
    hint("hint-dilation-center", "select the center of the dilation"),
    hint("hint-source-point", "select a source point"),
    hint("hint-image-point", "select its image point"),
];
const MARK_HINT: &[ToolHint] = &[hint(
    "hint-mark",
    "click a point and a trajectory to mark their incidence",
)];
const VISIBILITY_HINT: &[ToolHint] = &[hint(
    "hint-visibility",
    "click objects to show or hide them",
)];

#[derive(Clone, Copy)]
struct ToolSpec {
    name: &'static str,
    documentation: &'static str,
    name_id: &'static str,
    documentation_id: &'static str,
    icon: &'static str,
    input_count: usize,
    label_prefix: &'static str,
    commands: &'static [&'static str],
    toolbar: (usize, usize),
    transform: bool,
    hints: Hints,
}

// The enum and all metadata shared by the canvas, toolbar, completion and
// localization are declared together. Interaction remains in canvas handlers.
macro_rules! define_tools {
    ($(
        $variant:ident => {
            name: $name:literal, doc: $doc:literal, locale: $locale:literal,
            icon: $icon:literal, inputs: $inputs:literal, label: $label:literal,
            commands: [$($command:literal),* $(,)?], toolbar: ($stack:literal, $order:literal),
            transform: $transform:literal, hints: $hints:expr $(,)?
        }
    ),* $(,)?) => {
        /// A compact construction-tool state. Completed tools submit `GeoCommand`s.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub(crate) enum ActiveTool {
            $(#[doc = $doc] $variant),*
        }

        impl Default for ActiveTool {
            fn default() -> Self {
                Self::Move
            }
        }

        impl ActiveTool {
            pub(crate) const ALL: [Self; 36] = [$(Self::$variant),*];

            const fn spec(self) -> ToolSpec {
                match self {
                    $(Self::$variant => ToolSpec {
                        name: $name,
                        documentation: $doc,
                        name_id: concat!("tool-name-", $locale),
                        documentation_id: concat!("tool-doc-", $locale),
                        icon: include_str!(concat!("../icons/", $icon, ".geodesic.lisp")),
                        input_count: $inputs,
                        label_prefix: $label,
                        commands: &[$($command),*],
                        toolbar: ($stack, $order),
                        transform: $transform,
                        hints: $hints,
                    }),*
                }
            }
        }
    };
}

define_tools! {
    Move => { name: "Move", doc: "Select, drag, and marquee objects.", locale: "move", icon: "move", inputs: 0, label: "point", commands: ["move"], toolbar: (0, 0), transform: false, hints: Hints::Sequence(MOVE_HINT) },
    Point => { name: "Point", doc: "Create a free point, a point on an object, or an intersection.", locale: "point", icon: "point", inputs: 0, label: "point", commands: ["point"], toolbar: (3, 0), transform: false, hints: Hints::Sequence(POINT_HINT) },
    PointOnLocus => { name: "Point on object", doc: "Attach a movable point to a line, segment, ray, or circle.", locale: "point-on-object", icon: "point_on_locus", inputs: 1, label: "point_on_locus", commands: ["point_on_locus"], toolbar: (3, 1), transform: false, hints: Hints::Sequence(LOCUS_HINT) },
    EtcCenter => { name: "ETC center", doc: "Construct a triangle center from three ordered points.", locale: "etc-center", icon: "etc_center", inputs: 3, label: "point", commands: ["etc_center"], toolbar: (3, 5), transform: false, hints: Hints::Sequence(VERTEX_HINTS) },
    Line => { name: "Line", doc: "Draw an infinite line through two points.", locale: "line", icon: "line", inputs: 2, label: "line", commands: ["line"], toolbar: (4, 0), transform: false, hints: Hints::Sequence(TWO_POINT_HINTS) },
    Intersection => { name: "Intersect", doc: "Intersect two lines, segments, rays, or conics.", locale: "intersect", icon: "intersection", inputs: 2, label: "intersection", commands: ["intersection"], toolbar: (3, 2), transform: false, hints: Hints::Sequence(OBJECT_HINTS) },
    Tangent => { name: "Tangent", doc: "Draw tangent lines from a point to a conic.", locale: "tangent", icon: "tangent", inputs: 2, label: "tangent", commands: ["tangent"], toolbar: (5, 4), transform: false, hints: Hints::Sequence(TANGENT_HINTS) },
    Polar => { name: "Polar", doc: "Create a polar line, pole point, or conic-to-conic polarity.", locale: "polar", icon: "polar", inputs: 2, label: "polar", commands: ["pole", "polar", "polar_conic"], toolbar: (6, 0), transform: false, hints: Hints::Sequence(POLAR_HINTS) },
    Segment => { name: "Segment", doc: "Join two points with a bounded segment.", locale: "segment", icon: "segment", inputs: 2, label: "segment", commands: ["segment"], toolbar: (4, 1), transform: false, hints: Hints::Sequence(START_END_HINTS) },
    Ray => { name: "Ray", doc: "Draw a ray from an origin through another point.", locale: "ray", icon: "ray", inputs: 2, label: "ray", commands: ["ray"], toolbar: (4, 2), transform: false, hints: Hints::Sequence(RAY_HINTS) },
    Vector => { name: "Vector", doc: "Draw a vector from a start to an end point.", locale: "vector", icon: "vector", inputs: 2, label: "vector", commands: ["vector"], toolbar: (4, 3), transform: false, hints: Hints::Sequence(START_END_HINTS) },
    Parallel => { name: "Parallel", doc: "Draw the parallel to a line through a point.", locale: "parallel", icon: "parallel", inputs: 2, label: "parallel", commands: ["parallel"], toolbar: (5, 0), transform: false, hints: Hints::Sequence(POINT_LINE_HINTS) },
    Perpendicular => { name: "Perpendicular", doc: "Draw the perpendicular to a line through a point.", locale: "perpendicular", icon: "perpendicular", inputs: 2, label: "perpendicular", commands: ["perpendicular"], toolbar: (5, 1), transform: false, hints: Hints::Sequence(POINT_LINE_HINTS) },
    PerpendicularFoot => { name: "Perpendicular foot", doc: "Draw the foot of the perpendicular from a point to a line.", locale: "perpendicular-foot", icon: "perpendicular_foot", inputs: 2, label: "perpendicular_foot", commands: ["perpendicular_foot"], toolbar: (3, 4), transform: false, hints: Hints::Sequence(POINT_LINE_HINTS) },
    Midpoint => { name: "Midpoint or center", doc: "Find the midpoint of two points or the center of a conic.", locale: "midpoint", icon: "midpoint", inputs: 2, label: "midpoint", commands: ["midpoint", "center"], toolbar: (3, 3), transform: false, hints: Hints::Sequence(MIDPOINT_HINTS) },
    PerpendicularBisector => { name: "Perp bisector", doc: "Draw the perpendicular bisector of two points.", locale: "perpendicular-bisector", icon: "perpendicular_bisector", inputs: 2, label: "perpendicular_bisector", commands: ["perpendicular_bisector"], toolbar: (5, 2), transform: false, hints: Hints::Sequence(TWO_POINT_HINTS) },
    AngleBisector => { name: "Angle bisector", doc: "Bisect the angle at a vertex through two points.", locale: "angle-bisector", icon: "angle_bisector", inputs: 3, label: "angle_bisector", commands: ["angle_bisector"], toolbar: (5, 3), transform: false, hints: Hints::Sequence(ANGLE_HINTS) },
    CircleCenterPoint => { name: "Circle", doc: "Draw a circle from its center and a point on it.", locale: "circle", icon: "circle_center_point", inputs: 2, label: "circle", commands: ["circle_center_point"], toolbar: (7, 0), transform: false, hints: Hints::Sequence(CIRCLE_HINTS) },
    CircleDiameter => { name: "Circle from diameter", doc: "Draw the circle with two points as a diameter.", locale: "circle-diameter", icon: "circle_diameter", inputs: 2, label: "circle_diameter", commands: ["circle_diameter"], toolbar: (7, 1), transform: false, hints: Hints::Sequence(DIAMETER_HINTS) },
    CircleThreePoints => { name: "Circle through 3 points", doc: "Draw the circle through three points.", locale: "circle-three-points", icon: "circle_three_points", inputs: 3, label: "circle_three_points", commands: ["circle_three_points"], toolbar: (7, 2), transform: false, hints: Hints::Sequence(THREE_POINT_HINTS) },
    ConicFivePoints => { name: "Conic through 5 points", doc: "Draw the conic through five points.", locale: "conic-five-points", icon: "conic_five_points", inputs: 5, label: "conic", commands: ["conic_five_points"], toolbar: (7, 3), transform: false, hints: Hints::Sequence(CONIC_HINTS) },
    Ellipse => { name: "Ellipse", doc: "Draw an ellipse from its foci and a point.", locale: "ellipse", icon: "ellipse", inputs: 3, label: "ellipse", commands: ["ellipse"], toolbar: (7, 4), transform: false, hints: Hints::Sequence(ELLIPSE_HINTS) },
    Hyperbola => { name: "Hyperbola", doc: "Draw a hyperbola from its foci and a point.", locale: "hyperbola", icon: "hyperbola", inputs: 3, label: "hyperbola", commands: ["hyperbola"], toolbar: (7, 5), transform: false, hints: Hints::Sequence(HYPERBOLA_HINTS) },
    Parabola => { name: "Parabola", doc: "Draw a parabola from its focus and directrix.", locale: "parabola", icon: "parabola", inputs: 2, label: "parabola", commands: ["parabola"], toolbar: (7, 6), transform: false, hints: Hints::Sequence(PARABOLA_HINTS) },
    CircularArc => { name: "Circular arc", doc: "Draw a counterclockwise arc from a center and two points.", locale: "circular-arc", icon: "circular_arc", inputs: 3, label: "circular_arc", commands: ["circular_arc"], toolbar: (7, 7), transform: false, hints: Hints::Sequence(ARC_HINTS) },
    CircularSector => { name: "Circular sector", doc: "Draw a filled sector from a center and two points.", locale: "circular-sector", icon: "circular_sector", inputs: 3, label: "circular_sector", commands: ["circular_sector"], toolbar: (7, 8), transform: false, hints: Hints::Sequence(ARC_HINTS) },
    Semicircle => { name: "Semicircle", doc: "Draw the semicircle on two endpoints.", locale: "semicircle", icon: "semicircle", inputs: 2, label: "semicircle", commands: ["semicircle"], toolbar: (7, 9), transform: false, hints: Hints::Sequence(SEMICIRCLE_HINTS) },
    FilledPolygon => { name: "Polygon", doc: "Pick vertices and close at the first to fill a polygon.", locale: "polygon", icon: "filled_polygon", inputs: 0, label: "polygon", commands: ["filled_polygon"], toolbar: (2, 0), transform: false, hints: Hints::Sequence(POLYGON_HINT) },
    RegularPolygon => { name: "Regular polygon", doc: "Draw a regular polygon from one side and a vertex count.", locale: "regular-polygon", icon: "regular_polygon", inputs: 2, label: "regular_polygon", commands: ["regular_polygon"], toolbar: (2, 1), transform: false, hints: Hints::Sequence(REGULAR_POLYGON_HINTS) },
    ReflectLine => { name: "Reflect about line", doc: "Reflect an object across a line.", locale: "reflect-line", icon: "reflect_line", inputs: 2, label: "reflected_line", commands: ["reflect_line"], toolbar: (8, 0), transform: true, hints: Hints::Sequence(REFLECT_LINE_HINTS) },
    ReflectPoint => { name: "Reflect about point", doc: "Reflect an object across a point.", locale: "reflect-point", icon: "reflect_point", inputs: 2, label: "reflected_point", commands: ["reflect_point"], toolbar: (8, 1), transform: true, hints: Hints::Sequence(REFLECT_POINT_HINTS) },
    Translate => { name: "Translate", doc: "Translate an object from one point to another.", locale: "translate", icon: "translate", inputs: 3, label: "translated", commands: ["translate"], toolbar: (8, 3), transform: true, hints: Hints::Sequence(TRANSLATE_HINTS) },
    Rotate => { name: "Rotate", doc: "Rotate an object around a center or between two point pairs.", locale: "rotate", icon: "rotate", inputs: 4, label: "rotated", commands: ["rotate", "rotate_pairs"], toolbar: (8, 2), transform: true, hints: Hints::Rotation { center_pair: ROTATE_CENTER_HINTS, two_pairs: ROTATE_PAIRS_HINTS } },
    Dilate => { name: "Dilate", doc: "Scale an object around a center from one point to its image.", locale: "dilate", icon: "dilate", inputs: 4, label: "dilated", commands: ["dilate"], toolbar: (8, 4), transform: true, hints: Hints::Sequence(DILATE_HINTS) },
    Mark => { name: "Mark", doc: "Mark the incidences between a point and a trajectory.", locale: "mark", icon: "mark", inputs: 0, label: "mark", commands: ["mark", "unmark"], toolbar: (3, 6), transform: false, hints: Hints::Sequence(MARK_HINT) },
    Visibility => { name: "Show/Hide", doc: "Show or hide objects by clicking them.", locale: "show-hide", icon: "visibility", inputs: 0, label: "visibility", commands: ["hide", "show"], toolbar: (1, 0), transform: false, hints: Hints::Sequence(VISIBILITY_HINT) },
}

impl ActiveTool {
    pub(crate) const fn name(self) -> &'static str {
        self.spec().name
    }

    pub(crate) const fn documentation(self) -> &'static str {
        self.spec().documentation
    }

    pub(crate) const fn name_id(self) -> &'static str {
        self.spec().name_id
    }

    pub(crate) const fn documentation_id(self) -> &'static str {
        self.spec().documentation_id
    }

    pub(crate) const fn icon_source(self) -> &'static str {
        self.spec().icon
    }

    pub(crate) const fn input_count(self) -> usize {
        self.spec().input_count
    }

    pub(crate) const fn label_prefix(self) -> &'static str {
        self.spec().label_prefix
    }

    pub(crate) const fn commands(self) -> &'static [&'static str] {
        self.spec().commands
    }

    pub(crate) const fn is_transform(self) -> bool {
        self.spec().transform
    }

    pub(crate) fn input_hint(
        self,
        step: usize,
        similarity: SimilaritySourceChoice,
    ) -> &'static str {
        self.spec().hints.at(step, similarity).fallback
    }

    pub(crate) fn hint_id(self, step: usize, similarity: SimilaritySourceChoice) -> &'static str {
        self.spec().hints.at(step, similarity).id
    }
}

/// Toolbar stacks in display order, derived from the tool definitions.
pub(crate) fn toolbar_stacks() -> [Vec<ActiveTool>; 9] {
    let mut stacks: [Vec<ActiveTool>; 9] = std::array::from_fn(|_| Vec::new());
    for tool in ActiveTool::ALL {
        stacks[tool.spec().toolbar.0].push(tool);
    }
    for stack in &mut stacks {
        stack.sort_unstable_by_key(|tool| tool.spec().toolbar.1);
    }
    stacks
}
