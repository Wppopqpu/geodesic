use crate::{
    ComplexCoordinate, Label, ProjectiveLine, ProjectivePoint, RealAffinePoint, STANDARD_PRECISION,
};

/// A closed bounded straight locus between two real finite points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineSegment {
    /// The first endpoint.
    pub start: RealAffinePoint,
    /// The second endpoint.
    pub end: RealAffinePoint,
}

/// A one-sided straight locus from `origin` through `through`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineRay {
    /// The finite start point.
    pub origin: RealAffinePoint,
    /// A distinct point defining direction.
    pub through: RealAffinePoint,
}

/// A directed real-affine displacement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineVector {
    /// The tail of the vector.
    pub start: RealAffinePoint,
    /// The head of the vector.
    pub end: RealAffinePoint,
}

/// A complex projective conic written as
/// `a*x² + b*x*y + c*y² + d*x*z + e*y*z + f*z² = 0`.
///
/// Circle constructors produce conics through the two circular points at
/// infinity; the general constructors cover ellipses, hyperbolas, parabolas,
/// and the unique conic through five points. The value intentionally retains
/// complex coefficients even when its real affine locus is not drawable.
/// Constructed circles also retain their local center and squared radius:
/// expanding these into `f64` coefficients can lose local geometric detail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ComplexProjectiveConic {
    pub(super) coefficients: [ComplexCoordinate; 6],
    pub(super) circle: Option<CircleParameters>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CircleParameters {
    pub(super) center_x: ComplexCoordinate,
    pub(super) center_y: ComplexCoordinate,
    pub(super) radius_squared: ComplexCoordinate,
}

/// A finite real circle available to canvas and export adapters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineCircle {
    /// Center in the initial real affine chart.
    pub center: RealAffinePoint,
    /// Positive Euclidean radius.
    pub radius: f64,
}

/// Display classification for a conic's real affine locus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ConicRenderability {
    /// A supported real affine conic.
    Renderable(super::conic::AffineConic),
    /// Its complex coefficients have no stable real affine representative.
    NonReal,
    /// It is real but has no real affine points.
    NoRealPoints,
    /// Its projective locus is wholly at infinity in this chart.
    AtInfinity,
    /// It is a degenerate real locus without a supported curve.
    Degenerate,
    /// Classification is close to a tolerance or conditioning boundary.
    NumericallyUncertain,
}

impl ComplexProjectiveConic {
    /// Returns the stored, expanded homogeneous coefficients.
    ///
    /// For a distant constructed circle these coefficients can lose information;
    /// use geometric operations on the conic instead of reconstructing its
    /// center or radius from them.
    #[must_use]
    pub fn coefficients(&self) -> [ComplexCoordinate; 6] {
        self.coefficients
    }

    /// Builds a circle from a finite complex-affine center and squared radius.
    ///
    /// The result is incident with both circular points at infinity, so the
    /// circle invariant remains true over complex inputs.
    pub(crate) fn circle(
        center_x: ComplexCoordinate,
        center_y: ComplexCoordinate,
        radius_squared: ComplexCoordinate,
    ) -> Self {
        Self {
            coefficients: [
                ComplexCoordinate::new(1.0, 0.0),
                ComplexCoordinate::new(0.0, 0.0),
                ComplexCoordinate::new(1.0, 0.0),
                -center_x * 2.0,
                -center_y * 2.0,
                center_x * center_x + center_y * center_y - radius_squared,
            ],
            circle: Some(CircleParameters {
                center_x,
                center_y,
                radius_squared,
            }),
        }
    }

    /// Constructs a circle with a finite complex-affine center through a point.
    pub(crate) fn circle_center_point(
        center: ProjectivePoint,
        point: ProjectivePoint,
    ) -> Result<Self, crate::ProjectiveError> {
        let (center_x, center_y) = complex_affine_coordinates(center)?;
        let (point_x, point_y) = complex_affine_coordinates(point)?;
        let radius_squared = (point_x - center_x) * (point_x - center_x)
            + (point_y - center_y) * (point_y - center_y);
        if radius_squared.norm() <= STANDARD_PRECISION {
            return Err(crate::ProjectiveError::DegenerateConic);
        }
        Ok(Self::circle(center_x, center_y, radius_squared))
    }

    /// Constructs a circle whose two arguments are the ends of a diameter.
    ///
    /// The center is their midpoint and the squared radius is a quarter of
    /// their squared distance, computed in complex affine coordinates so the
    /// result stays exact for complex points.
    pub(crate) fn circle_diameter(
        first: ProjectivePoint,
        second: ProjectivePoint,
    ) -> Result<Self, crate::ProjectiveError> {
        let (first_x, first_y) = complex_affine_coordinates(first)?;
        let (second_x, second_y) = complex_affine_coordinates(second)?;
        let center_x = (first_x + second_x) * 0.5;
        let center_y = (first_y + second_y) * 0.5;
        let delta_x = second_x - first_x;
        let delta_y = second_y - first_y;
        let radius_squared = (delta_x * delta_x + delta_y * delta_y) * 0.25;
        if radius_squared.norm() <= STANDARD_PRECISION {
            return Err(crate::ProjectiveError::DegenerateConic);
        }
        Ok(Self::circle(center_x, center_y, radius_squared))
    }

    /// Constructs a circle with a finite complex-affine center and real radius.
    pub(crate) fn circle_center_radius(
        center: ProjectivePoint,
        radius: f64,
    ) -> Result<Self, crate::ProjectiveError> {
        let (center_x, center_y) = complex_affine_coordinates(center)?;
        if !radius.is_finite() || radius <= STANDARD_PRECISION {
            return Err(crate::ProjectiveError::DegenerateConic);
        }
        Ok(Self::circle(center_x, center_y, (radius * radius).into()))
    }

    /// Constructs the unique circle through three non-degenerate projective points.
    pub(crate) fn circle_three_points(
        first: ProjectivePoint,
        second: ProjectivePoint,
        third: ProjectivePoint,
    ) -> Result<Self, crate::ProjectiveError> {
        let [(x1, y1), (x2, y2), (x3, y3)] = [first, second, third]
            .map(complex_affine_coordinates)
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| crate::ProjectiveError::DegenerateConic)?;
        let (dx2, dy2) = (x2 - x1, y2 - y1);
        let (dx3, dy3) = (x3 - x1, y3 - y1);
        let determinant = dx2 * dy3 - dx3 * dy2;
        if determinant.norm() <= STANDARD_PRECISION {
            return Err(crate::ProjectiveError::DegenerateConic);
        }
        let norm2 = dx2 * dx2 + dy2 * dy2;
        let norm3 = dx3 * dx3 + dy3 * dy3;
        let center_x = (norm2 * dy3 - norm3 * dy2) / (2.0 * determinant);
        let center_y = (dx2 * norm3 - dx3 * norm2) / (2.0 * determinant);
        Ok(Self::circle(
            x1 + center_x,
            y1 + center_y,
            center_x * center_x + center_y * center_y,
        ))
    }

    /// Evaluates conic incidence using the centralized numeric precision.
    #[allow(
        clippy::many_single_char_names,
        reason = "The coefficient names mirror the homogeneous conic equation."
    )]
    #[must_use]
    pub fn is_incident_with(&self, point: ProjectivePoint) -> bool {
        if let Some(circle) = self.circle {
            return circle_is_incident(circle, point);
        }
        let Ok([x, y, z]) = crate::projective::normalized(point.coordinates()) else {
            return false;
        };
        let Some([a, b, c, d, e, f]) = normalized_real_coefficients(self.coefficients) else {
            return false;
        };
        let value = a * x * x + b * x * y + c * y * y + d * x * z + e * y * z + f * z * z;
        value.norm() <= STANDARD_PRECISION
    }

    /// Classifies the real affine circle represented by this conic.
    ///
    /// Non-circular conics report [`ConicRenderability::NonReal`] so existing
    /// circle-only callers keep their meaning; use [`Self::renderability`] for
    /// the general classification.
    #[must_use]
    pub fn circle_renderability(&self) -> ConicRenderability {
        match self.renderability() {
            ConicRenderability::Renderable(super::conic::AffineConic::Circle(circle)) => {
                ConicRenderability::Renderable(super::conic::AffineConic::Circle(circle))
            }
            ConicRenderability::Renderable(_) => ConicRenderability::NonReal,
            other => other,
        }
    }
}

fn circle_is_incident(circle: CircleParameters, point: ProjectivePoint) -> bool {
    let [x, y, z] = point.coordinates();
    let dx = x - circle.center_x * z;
    let dy = y - circle.center_y * z;
    let scale = dx.norm().max(dy.norm()).max(z.norm());
    if !scale.is_finite() || scale == 0.0 {
        return false;
    }
    let (dx, dy, normalized_z) = (dx / scale, dy / scale, z / scale);
    let value = dx * dx + dy * dy - circle.radius_squared * normalized_z * normalized_z;
    let rounding = 16.0
        * f64::EPSILON
        * (x.norm() + y.norm() + (circle.center_x.norm() + circle.center_y.norm()) * z.norm())
        / scale;
    if !rounding.is_finite()
        || !circle.radius_squared.re.is_finite()
        || !circle.radius_squared.im.is_finite()
    {
        return false;
    }
    let tolerance = STANDARD_PRECISION + rounding * (1.0 + circle.radius_squared.norm());
    tolerance.is_finite() && value.norm() <= tolerance
}

fn complex_affine_coordinates(
    point: ProjectivePoint,
) -> Result<(ComplexCoordinate, ComplexCoordinate), crate::ProjectiveError> {
    let [x, y, z] = crate::projective::normalized(point.coordinates())?;
    if z.norm() == 0.0 {
        return Err(crate::ProjectiveError::NonFiniteConicCenter);
    }
    let coordinates = (x / z, y / z);
    if [coordinates.0, coordinates.1]
        .iter()
        .all(|value| value.re.is_finite() && value.im.is_finite())
    {
        Ok(coordinates)
    } else {
        Err(crate::ProjectiveError::NonFiniteConicCenter)
    }
}

pub(super) fn determinant3(matrix: [[ComplexCoordinate; 3]; 3]) -> ComplexCoordinate {
    matrix[0][0] * (matrix[1][1] * matrix[2][2] - matrix[1][2] * matrix[2][1])
        - matrix[0][1] * (matrix[1][0] * matrix[2][2] - matrix[1][2] * matrix[2][0])
        + matrix[0][2] * (matrix[1][0] * matrix[2][1] - matrix[1][1] * matrix[2][0])
}

pub(super) fn normalized_real_coefficients(
    coefficients: [ComplexCoordinate; 6],
) -> Option<[ComplexCoordinate; 6]> {
    let scale = coefficients.iter().fold(0.0_f64, |scale, value| {
        scale.max(value.re.abs()).max(value.im.abs())
    });
    if !scale.is_finite() || scale == 0.0 {
        return None;
    }
    let scaled = coefficients.map(|value| value / scale);
    let pivot = scaled.iter().copied().reduce(|left, right| {
        if left.norm_sqr() >= right.norm_sqr() {
            left
        } else {
            right
        }
    })?;
    (pivot.norm() > 0.0).then(|| scaled.map(|value| value / pivot))
}

/// A real-affine circular arc traversed counterclockwise from `start` to `end`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineCircularArc {
    /// Circle center.
    pub center: RealAffinePoint,
    /// First point of the arc.
    pub start: RealAffinePoint,
    /// Final point of the arc.
    pub end: RealAffinePoint,
}

/// A filled real-affine circular sector traversed counterclockwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineCircularSector {
    /// Circle center.
    pub center: RealAffinePoint,
    /// First radial boundary point.
    pub start: RealAffinePoint,
    /// Final radial boundary point.
    pub end: RealAffinePoint,
}

/// Which output of a two-line angle-bisector construction this label names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineAngleBisectorBranch {
    /// The normalized signed-distance sum.
    Sum,
    /// The normalized signed-distance difference.
    Difference,
}

/// A parameter along a supporting locus.
///
/// Real parameters keep the ordinary affine path semantics. A complex
/// parameter is accepted on an unbounded straight locus and on a conic: on a
/// line it parameterizes the complex projective line apart from its point at
/// infinity, and on a circle it is a complex polar angle. Bounded or
/// directional loci accept only real parameters. On a line the parameter
/// follows the stored homogeneous representative's orientation, so the
/// evaluated point moves continuously with the locus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocusParameter {
    value: ComplexCoordinate,
}

impl LocusParameter {
    /// Builds a real path parameter.
    #[must_use]
    pub const fn real(value: f64) -> Self {
        Self {
            value: ComplexCoordinate::new(value, 0.0),
        }
    }

    /// Builds a complex path parameter.
    #[must_use]
    pub const fn complex(re: f64, im: f64) -> Self {
        Self {
            value: ComplexCoordinate::new(re, im),
        }
    }

    /// Returns the parameter as a complex number.
    #[must_use]
    pub const fn value(self) -> ComplexCoordinate {
        self.value
    }

    /// Returns the real part of the parameter.
    #[must_use]
    pub const fn real_part(self) -> f64 {
        self.value.re
    }

    /// Returns whether both components are finite.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.value.re.is_finite() && self.value.im.is_finite()
    }

    /// Returns whether the imaginary part is exactly zero.
    #[must_use]
    pub fn is_real(self) -> bool {
        self.value.im == 0.0
    }
}

/// Selects which conic locus is produced by a conic-to-conic polarity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolarConicMode {
    /// The locus of polars of points on the target conic.
    PolarLines,
    /// The locus of poles of tangents to the target conic.
    PoleLocus,
}

impl PolarConicMode {
    /// Stable English spelling used by command and document adapters.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PolarLines => "polar_lines",
            Self::PoleLocus => "pole_locus",
        }
    }

    /// Parses the stable command and document spelling.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "polar_lines" => Some(Self::PolarLines),
            "pole_locus" => Some(Self::PoleLocus),
            _ => None,
        }
    }
}

/// A declared construction rule for a geometric object.
#[derive(Clone, Debug, PartialEq)]
pub enum ObjectDefinition {
    /// An independently supplied point.
    FreePoint(ProjectivePoint),
    /// An independently supplied line.
    FreeLine(ProjectiveLine),
    /// A line derived from two existing points.
    LineThrough { first: Label, second: Label },
    /// One tracked branch of the intersection of two existing loci.
    Intersection {
        first: Label,
        second: Label,
        branch: u32,
    },
    /// The n-th surviving solution in the pair's stable remaining view after
    /// each excluded point consumes its nearest unconsumed occurrence.
    RemainingIntersection {
        first: Label,
        second: Label,
        excluded: Vec<Label>,
        index: u32,
    },
    /// A line parallel to an existing line through an existing point.
    ParallelThrough { point: Label, line: Label },
    /// A Euclidean-affine perpendicular to an existing line through an existing point.
    PerpendicularThrough { point: Label, line: Label },
    /// The orthogonal projection of a point onto the supporting line of an
    /// existing line, segment, or ray.
    ///
    /// A foot on a bounded track may lie outside it: the projection uses the
    /// supporting line, matching how intersections treat bounded tracks.
    PerpendicularFoot { point: Label, line: Label },
    /// A bounded segment between two real finite points.
    Segment { start: Label, end: Label },
    /// A ray through two real finite points.
    Ray { origin: Label, through: Label },
    /// A vector between two real finite points.
    Vector { start: Label, end: Label },
    /// A circle through the circular points at infinity, defined by center and point.
    CircleCenterPoint { center: Label, point: Label },
    /// A circle through the circular points at infinity with two diameter ends.
    CircleDiameter { first: Label, second: Label },
    /// A circle through the circular points at infinity, defined by center and radius.
    CircleCenterRadius { center: Label, radius: f64 },
    /// A circle through three projective points.
    CircleThreePoints {
        first: Label,
        second: Label,
        third: Label,
    },
    /// A conic through five points.
    ConicFivePoints {
        first: Label,
        second: Label,
        third: Label,
        fourth: Label,
        fifth: Label,
    },
    /// An ellipse from two foci and a point on it.
    EllipseFociPoint {
        first_focus: Label,
        second_focus: Label,
        point: Label,
    },
    /// A hyperbola from two foci and a point on it.
    HyperbolaFociPoint {
        first_focus: Label,
        second_focus: Label,
        point: Label,
    },
    /// A parabola from a focus and a directrix.
    ParabolaFocusDirectrix { focus: Label, directrix: Label },
    /// The center of a conic, or its point at infinity for a parabola.
    ConicCenter { conic: Label },
    /// The pole of a line with respect to a non-degenerate conic.
    PoleFromLine { line: Label, conic: Label },
    /// The polar line of a point with respect to a non-degenerate conic.
    PolarFromPoint { point: Label, conic: Label },
    /// A conic-to-conic polarity derived from a reference and target conic.
    PolarConic {
        reference: Label,
        target: Label,
        mode: PolarConicMode,
    },
    /// The tangent line at a point incident with a non-degenerate conic.
    TangentAtPoint { point: Label, conic: Label },
    /// The contact point of a marked or explicit tangent line and conic.
    TangentPoint { tangent: Label, conic: Label },
    /// One canonical tangent line from a point to a conic.
    TangentFromPoint {
        point: Label,
        conic: Label,
        index: u32,
    },
    /// One canonical common tangent line of two conics.
    CommonTangent {
        first: Label,
        second: Label,
        index: u32,
    },
    /// The n-th point/conic tangent after consuming excluded tangent lines.
    RemainingTangentFromPoint {
        point: Label,
        conic: Label,
        excluded: Vec<Label>,
        index: u32,
    },
    /// The n-th common tangent after consuming excluded tangent lines.
    RemainingCommonTangent {
        first: Label,
        second: Label,
        excluded: Vec<Label>,
        index: u32,
    },
    /// A real circular arc with center, start and end points.
    CircularArc {
        center: Label,
        start: Label,
        end: Label,
    },
    /// A filled real circular sector with center, start and end points.
    CircularSector {
        center: Label,
        start: Label,
        end: Label,
    },
    /// A real semicircular arc from `start` to `end`.
    Semicircle { start: Label, end: Label },
    /// A filled region defined by ordered real-affine point references.
    FilledPolygon { vertices: Vec<Label> },
    /// The nonnegative area of a filled polygon.
    PolygonArea { polygon: Label },
    /// A translated image of another filled polygon.
    TranslatedPolygon { polygon: Label, dx: f64, dy: f64 },
    /// A regular filled polygon determined by the first directed side.
    RegularPolygon {
        first: Label,
        second: Label,
        sides: u32,
    },
    /// One vertex of a regular polygon's evaluated outline.
    RegularPolygonVertex { polygon: Label, index: u32 },
    /// A transformed image of another construction object.
    Transformed {
        object: Label,
        transform: super::transform::TransformDefinition,
    },
    /// The midpoint of two real finite points.
    Midpoint { first: Label, second: Label },
    /// The homogeneous barycentric combination `u*A + v*B + w*C` of three
    /// real finite points.
    TriangleCenter {
        first: Label,
        second: Label,
        third: Label,
        weights: [f64; 3],
    },
    /// An ETC center evaluated from its id and three ordered vertices.
    EtcCenter {
        id: u32,
        first: Label,
        second: Label,
        third: Label,
        mode: crate::Extraversion,
    },
    /// The perpendicular bisector of two real finite points.
    PerpendicularBisector { first: Label, second: Label },
    /// The internal angle bisector through a real finite vertex.
    AngleBisector {
        first: Label,
        vertex: Label,
        second: Label,
    },
    /// One output of a two-line angle-bisector construction shared by `group`.
    LineAngleBisector {
        group: Label,
        peer: Label,
        first: Label,
        second: Label,
        branch: LineAngleBisectorBranch,
    },
    /// A semi-free real-affine point parameterized by a supported locus.
    PointOnLocus {
        locus: Label,
        parameter: LocusParameter,
    },
}

/// Broad evaluation family shared by construction-definition adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ObjectDefinitionKind {
    Free,
    Polygon,
    Straight,
    Conic,
    Curve,
    Compound,
}

impl ObjectDefinition {
    /// Classifies a definition without inspecting its label payload.
    pub(crate) const fn kind(&self) -> ObjectDefinitionKind {
        match self {
            Self::FreePoint(_) | Self::FreeLine(_) => ObjectDefinitionKind::Free,
            Self::FilledPolygon { .. }
            | Self::PolygonArea { .. }
            | Self::TranslatedPolygon { .. }
            | Self::RegularPolygon { .. }
            | Self::RegularPolygonVertex { .. } => ObjectDefinitionKind::Polygon,
            Self::LineThrough { .. }
            | Self::Intersection { .. }
            | Self::ParallelThrough { .. }
            | Self::PerpendicularThrough { .. }
            | Self::PerpendicularFoot { .. }
            | Self::Segment { .. }
            | Self::Ray { .. }
            | Self::Vector { .. }
            | Self::PointOnLocus { .. }
            | Self::Midpoint { .. }
            | Self::TriangleCenter { .. }
            | Self::EtcCenter { .. }
            | Self::PerpendicularBisector { .. }
            | Self::AngleBisector { .. }
            | Self::LineAngleBisector { .. } => ObjectDefinitionKind::Straight,
            Self::CircleCenterPoint { .. }
            | Self::CircleDiameter { .. }
            | Self::CircleCenterRadius { .. }
            | Self::CircleThreePoints { .. }
            | Self::ConicFivePoints { .. }
            | Self::EllipseFociPoint { .. }
            | Self::HyperbolaFociPoint { .. }
            | Self::ParabolaFocusDirectrix { .. }
            | Self::ConicCenter { .. }
            | Self::PoleFromLine { .. }
            | Self::PolarFromPoint { .. }
            | Self::PolarConic { .. }
            | Self::TangentAtPoint { .. }
            | Self::TangentPoint { .. }
            | Self::TangentFromPoint { .. }
            | Self::CommonTangent { .. } => ObjectDefinitionKind::Conic,
            Self::CircularArc { .. } | Self::CircularSector { .. } | Self::Semicircle { .. } => {
                ObjectDefinitionKind::Curve
            }
            Self::RemainingIntersection { .. }
            | Self::RemainingTangentFromPoint { .. }
            | Self::RemainingCommonTangent { .. }
            | Self::Transformed { .. } => ObjectDefinitionKind::Compound,
        }
    }
}

/// An evaluated geometric value.
#[derive(Clone, Debug, PartialEq)]
pub enum GeometricObject {
    /// A point in the complex projective plane.
    Point(ProjectivePoint),
    /// A line in the complex projective plane.
    Line(ProjectiveLine),
    /// A bounded real-affine segment.
    Segment(AffineSegment),
    /// A one-sided real-affine ray.
    Ray(AffineRay),
    /// A directed real-affine vector.
    Vector(AffineVector),
    /// A complex projective conic.
    Conic(ComplexProjectiveConic),
    /// A bounded real-affine circular arc.
    CircularArc(AffineCircularArc),
    /// A bounded filled real-affine circular sector.
    CircularSector(AffineCircularSector),
    /// A filled real-affine region without independent edges.
    FilledPolygon(crate::FilledPolygon),
    /// A real-valued measurement.
    Measurement(f64),
}

impl GeometricObject {
    /// Returns the projective point this object denotes in a point position.
    ///
    /// A point denotes itself. A line, segment, ray, or vector denotes the
    /// point at infinity of its direction. Other objects, and the line at
    /// infinity, have no point value.
    #[must_use]
    pub fn point_value(&self) -> Option<ProjectivePoint> {
        match self {
            Self::Point(point) => Some(*point),
            Self::Line(line) => line.point_at_infinity().ok(),
            Self::Segment(segment) => direction_point(segment.start, segment.end),
            Self::Ray(ray) => direction_point(ray.origin, ray.through),
            Self::Vector(vector) => direction_point(vector.start, vector.end),
            Self::Conic(_)
            | Self::CircularArc(_)
            | Self::CircularSector(_)
            | Self::FilledPolygon(_)
            | Self::Measurement(_) => None,
        }
    }
}

fn direction_point(start: RealAffinePoint, end: RealAffinePoint) -> Option<ProjectivePoint> {
    ProjectivePoint::new(
        ComplexCoordinate::new(end.x - start.x, 0.0),
        ComplexCoordinate::new(end.y - start.y, 0.0),
        ComplexCoordinate::new(0.0, 0.0),
    )
    .ok()
}
