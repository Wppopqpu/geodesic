//! Construction tools and their step hints.

use crate::state::SimilaritySourceChoice;

/// A compact construction-tool state. Each completed tool submits one `GeoCommand`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum ActiveTool {
    /// Select and move free objects.
    #[default]
    Move,
    /// Create a free point at the cursor.
    Point,
    /// Create a movable point constrained to a line, segment, or ray.
    PointOnLocus,
    /// Construct an ETC triangle center from three ordered points.
    EtcCenter,
    /// Create an infinite line through two points.
    Line,
    /// Create an intersection of two supported loci.
    Intersection,
    /// Create tangent lines from a point to a conic.
    Tangent,
    /// Create a polar line, pole point, or conic-to-conic polarity.
    Polar,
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
    /// Construct the foot of the perpendicular from a point to a supporting line.
    PerpendicularFoot,
    /// Select two points for their midpoint, or a conic for its center.
    Midpoint,
    /// Select two points to create their perpendicular bisector.
    PerpendicularBisector,
    /// Select three points in first-vertex-second order.
    AngleBisector,
    /// Select a center and a point on the circle.
    CircleCenterPoint,
    /// Select two points that are the ends of a diameter.
    CircleDiameter,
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

/// Step hints for tools whose inputs follow the same sequence.
const FIRST_POINT: &[&str] = &["select the first point", "select the second point"];
const FIRST_OBJECT: &[&str] = &["select the first object", "select the second object"];
const START_END: &[&str] = &["select the start point", "select the end point"];
const RAY: &[&str] = &[
    "select the origin point",
    "select a point the ray passes through",
];
const POINT_AND_LINE: &[&str] = &["select a point", "select a line, segment, or ray"];
const MIDPOINT: &[&str] = &["select two points or a conic", "select the second point"];
const ANGLE_BISECTOR: &[&str] = &[
    "select the first point",
    "select the vertex",
    "select the second point",
];
const CIRCLE_CENTER: &[&str] = &["select the center", "select a point on the circle"];
const CIRCLE_DIAMETER: &[&str] = &["select one end of the diameter", "select the other end"];
const THREE_POINTS: &[&str] = &[
    "select the first point",
    "select the second point",
    "select the third point",
];
const CONIC_FIVE: &[&str] = &[
    "select the first of five points",
    "select the second of five points",
    "select the third of five points",
    "select the fourth of five points",
    "select the fifth of five points",
];
const ELLIPSE: &[&str] = &[
    "select the first focus",
    "select the second focus",
    "select a point on the ellipse",
];
const HYPERBOLA: &[&str] = &[
    "select the first focus",
    "select the second focus",
    "select a point on the hyperbola",
];
const PARABOLA: &[&str] = &["select the focus", "select the directrix line"];
const ARC: &[&str] = &[
    "select the center",
    "select the start point",
    "select the end point",
];
const SEMICIRCLE: &[&str] = &["select the first endpoint", "select the second endpoint"];
const REGULAR_POLYGON: &[&str] = &["select the first vertex", "select the second vertex"];
const REFLECT_LINE: &[&str] = &["select an object to reflect", "select the mirror line"];
const REFLECT_POINT: &[&str] = &["select an object to reflect", "select the center point"];
const TRANSLATE: &[&str] = &[
    "select an object to translate",
    "select the start point of the translation",
    "select the end point of the translation",
];
const DILATE: &[&str] = &[
    "select an object to dilate",
    "select the center of the dilation",
    "select a source point",
    "select its image point",
];

/// Picks the hint for a step, repeating the last hint past the end.
const fn hint(step: usize, hints: &[&'static str]) -> &'static str {
    if step < hints.len() {
        hints[step]
    } else {
        hints[hints.len() - 1]
    }
}

/// Hints for the rotation tool, whose steps depend on the source choice.
const fn rotate_hint(similarity: SimilaritySourceChoice, step: usize) -> &'static str {
    match similarity {
        SimilaritySourceChoice::CenterPair => hint(
            step,
            &[
                "select an object to rotate",
                "select the center of rotation",
                "select a source point",
                "select its image point",
            ],
        ),
        SimilaritySourceChoice::TwoPairs => hint(
            step,
            &[
                "select an object to rotate",
                "select the first source point",
                "select its image point",
                "select the second source point",
                "select its image point",
            ],
        ),
    }
}

impl ActiveTool {
    pub(crate) const ALL: [Self; 37] = [
        Self::Move,
        Self::Point,
        Self::PointOnLocus,
        Self::EtcCenter,
        Self::Line,
        Self::Intersection,
        Self::Tangent,
        Self::Polar,
        Self::Segment,
        Self::Ray,
        Self::Vector,
        Self::Parallel,
        Self::Perpendicular,
        Self::PerpendicularFoot,
        Self::Midpoint,
        Self::PerpendicularBisector,
        Self::AngleBisector,
        Self::CircleCenterPoint,
        Self::CircleDiameter,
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
            Self::EtcCenter => "ETC center",
            Self::Line => "Line",
            Self::Intersection => "Intersect",
            Self::Tangent => "Tangent",
            Self::Polar => "Polar",
            Self::Segment => "Segment",
            Self::Ray => "Ray",
            Self::Vector => "Vector",
            Self::Parallel => "Parallel",
            Self::Perpendicular => "Perpendicular",
            Self::PerpendicularFoot => "Perpendicular foot",
            Self::Midpoint => "Midpoint or center",
            Self::PerpendicularBisector => "Perp bisector",
            Self::AngleBisector => "Angle bisector",
            Self::CircleCenterPoint => "Circle",
            Self::CircleDiameter => "Circle from diameter",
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
            Self::EtcCenter => "Construct a triangle center from three ordered points.",
            Self::Line => "Draw an infinite line through two points.",
            Self::Intersection => "Intersect two lines, segments, rays, or conics.",
            Self::Tangent => "Draw tangent lines from a point to a conic.",
            Self::Polar => "Create a polar line, pole point, or conic-to-conic polarity.",
            Self::Segment => "Join two points with a bounded segment.",
            Self::Ray => "Draw a ray from an origin through another point.",
            Self::Vector => "Draw a vector from a start to an end point.",
            Self::Parallel => "Draw the parallel to a line through a point.",
            Self::Perpendicular => "Draw the perpendicular to a line through a point.",
            Self::PerpendicularFoot => "Draw the foot of the perpendicular from a point to a line.",
            Self::Midpoint => "Find the midpoint of two points or the center of a conic.",
            Self::PerpendicularBisector => "Draw the perpendicular bisector of two points.",
            Self::AngleBisector => "Bisect the angle at a vertex through two points.",
            Self::CircleCenterPoint => "Draw a circle from its center and a point on it.",
            Self::CircleDiameter => "Draw the circle with two points as a diameter.",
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
            | Self::Tangent
            | Self::Polar
            | Self::Segment
            | Self::Ray
            | Self::Vector
            | Self::Parallel
            | Self::Perpendicular
            | Self::PerpendicularFoot
            | Self::Midpoint
            | Self::PerpendicularBisector
            | Self::CircleCenterPoint
            | Self::CircleDiameter
            | Self::Semicircle
            | Self::Parabola
            | Self::RegularPolygon => 2,
            Self::ReflectLine | Self::ReflectPoint => 2,
            Self::Translate => 3,
            Self::Rotate | Self::Dilate => 4,
            Self::AngleBisector
            | Self::EtcCenter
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
    /// What the user should select next, for the given zero-based input step.
    ///
    /// Every tool has a step-specific hint; a step past the last input keeps
    /// the final hint instead of panicking.
    pub(crate) const fn input_hint(
        self,
        step: usize,
        similarity: SimilaritySourceChoice,
    ) -> &'static str {
        match self {
            Self::Move => "select and drag free objects",
            Self::Point => "click the canvas to create a point",
            Self::PointOnLocus => "select a line, segment, ray, or circle",
            Self::EtcCenter => hint(
                step,
                &["select vertex A", "select vertex B", "select vertex C"],
            ),
            Self::Line | Self::PerpendicularBisector => hint(step, FIRST_POINT),
            Self::Intersection => hint(step, FIRST_OBJECT),
            Self::Tangent => hint(
                step,
                &["select a point or conic", "select the second object"],
            ),
            Self::Polar => hint(
                step,
                &[
                    "select a point, line, segment, ray, or conic",
                    "select a conic",
                ],
            ),
            Self::Segment | Self::Vector => hint(step, START_END),
            Self::Ray => hint(step, RAY),
            Self::Parallel | Self::Perpendicular | Self::PerpendicularFoot => {
                hint(step, POINT_AND_LINE)
            }
            Self::Midpoint => hint(step, MIDPOINT),
            Self::AngleBisector => hint(step, ANGLE_BISECTOR),
            Self::CircleCenterPoint => hint(step, CIRCLE_CENTER),
            Self::CircleDiameter => hint(step, CIRCLE_DIAMETER),
            Self::CircleThreePoints => hint(step, THREE_POINTS),
            Self::ConicFivePoints => hint(step, CONIC_FIVE),
            Self::Ellipse => hint(step, ELLIPSE),
            Self::Hyperbola => hint(step, HYPERBOLA),
            Self::Parabola => hint(step, PARABOLA),
            Self::CircularArc | Self::CircularSector => hint(step, ARC),
            Self::Semicircle => hint(step, SEMICIRCLE),
            Self::FilledPolygon => "select vertices; close at the first vertex",
            Self::RegularPolygon => hint(step, REGULAR_POLYGON),
            Self::ReflectLine => hint(step, REFLECT_LINE),
            Self::ReflectPoint => hint(step, REFLECT_POINT),
            Self::Translate => hint(step, TRANSLATE),
            Self::Rotate => rotate_hint(similarity, step),
            Self::Dilate => hint(step, DILATE),
            Self::PolygonArea => "select a filled polygon",
            Self::Mark => "click a point and a trajectory to mark their incidence",
            Self::Visibility => "click objects to show or hide them",
        }
    }

    pub(crate) const fn label_prefix(self) -> &'static str {
        match self {
            Self::Move | Self::Point | Self::EtcCenter => "point",
            Self::PointOnLocus => "point_on_locus",
            Self::Line => "line",
            Self::Intersection => "intersection",
            Self::Tangent => "tangent",
            Self::Polar => "polar",
            Self::Segment => "segment",
            Self::Ray => "ray",
            Self::Vector => "vector",
            Self::Parallel => "parallel",
            Self::Perpendicular => "perpendicular",
            Self::PerpendicularFoot => "perpendicular_foot",
            Self::Midpoint => "midpoint",
            Self::PerpendicularBisector => "perpendicular_bisector",
            Self::AngleBisector => "angle_bisector",
            Self::CircleCenterPoint => "circle",
            Self::CircleDiameter => "circle_diameter",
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
