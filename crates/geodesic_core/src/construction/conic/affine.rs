//! Real affine conic shapes and adaptive sampling of their locus.

use crate::{AffineCircle, RealAffinePoint};
use std::f64::consts::{PI, TAU};

/// A rectangular window in the real affine chart used to bound sampling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineView {
    /// Window center.
    pub center: RealAffinePoint,
    /// Half the window width.
    pub half_width: f64,
    /// Half the window height.
    pub half_height: f64,
}

impl AffineView {
    fn radius(self) -> f64 {
        self.half_width.abs().hypot(self.half_height.abs()).max(1.0)
    }
}

/// A real affine ellipse with orthogonal axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineEllipse {
    /// Ellipse center.
    pub center: RealAffinePoint,
    /// Longer semi-axis.
    pub semi_major: f64,
    /// Shorter semi-axis.
    pub semi_minor: f64,
    /// Angle of the major axis in radians.
    pub rotation: f64,
}

/// A real affine hyperbola with orthogonal axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineHyperbola {
    /// Hyperbola center.
    pub center: RealAffinePoint,
    /// Semi-axis along the opening direction.
    pub semi_transverse: f64,
    /// Semi-axis perpendicular to the opening direction.
    pub semi_conjugate: f64,
    /// Angle of the transverse axis in radians.
    pub rotation: f64,
}

/// A real affine parabola.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineParabola {
    /// Parabola vertex.
    pub vertex: RealAffinePoint,
    /// Distance from the vertex to the focus.
    pub focal_length: f64,
    /// Angle of the opening direction in radians.
    pub rotation: f64,
}

/// Two real affine line components of a degenerate conic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineLinePair {
    /// First line component.
    pub first: crate::RealAffineLine,
    /// Second line component.
    pub second: crate::RealAffineLine,
}

/// A real affine conic with a supported parametric form.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AffineConic {
    /// A circle.
    Circle(AffineCircle),
    /// An ellipse.
    Ellipse(AffineEllipse),
    /// A hyperbola.
    Hyperbola(AffineHyperbola),
    /// A parabola.
    Parabola(AffineParabola),
    /// Two real affine lines.
    LinePair(AffineLinePair),
    /// One real affine line with multiplicity two.
    DoubleLine(crate::RealAffineLine),
    /// One real affine point where two complex conjugate lines meet.
    Point(RealAffinePoint),
}

/// Minimum segments used to sample one closed conic loop.
const CLOSED_SEGMENTS: u32 = 192;
/// Maximum segments for a closed loop; deeper zooms accept coarser chords.
const MAX_CLOSED_SEGMENTS: u32 = 2048;
/// Recursion depth limit for one adaptively sampled open branch.
const OPEN_REFINEMENT_DEPTH: u32 = 9;
/// Target chord error as a fraction of the view radius (about one pixel).
const SAMPLING_ERROR_FRACTION: f64 = 1.0 / 500.0;

impl AffineConic {
    /// Samples the real affine locus inside a view as connected polylines.
    ///
    /// Closed loops repeat their first point at the end. Open branches are
    /// bounded by the view's radius.
    #[must_use]
    pub fn polylines(self, view: AffineView) -> Vec<Vec<RealAffinePoint>> {
        let radius = view.radius();
        let tolerance = sampling_tolerance(view);
        match self {
            Self::Circle(circle) => vec![sample_closed(
                circle.center,
                circle.radius,
                circle.radius,
                0.0,
                view,
            )],
            Self::Ellipse(ellipse) => vec![sample_closed(
                ellipse.center,
                ellipse.semi_major,
                ellipse.semi_minor,
                ellipse.rotation,
                view,
            )],
            Self::Hyperbola(hyperbola) => sample_hyperbola(hyperbola, view, radius, tolerance),
            Self::Parabola(parabola) => vec![sample_parabola(parabola, view, radius, tolerance)],
            Self::LinePair(pair) => vec![
                sample_line(pair.first, view),
                sample_line(pair.second, view),
            ],
            Self::DoubleLine(line) => vec![sample_line(line, view)],
            Self::Point(point) => vec![vec![point]],
        }
    }

    /// Every sampled point of the locus inside a view.
    #[must_use]
    pub fn sample_points(self, view: AffineView) -> Vec<RealAffinePoint> {
        self.polylines(view).into_iter().flatten().collect()
    }
}

/// Target chord error in world units for a view.
fn sampling_tolerance(view: AffineView) -> f64 {
    view.radius() * SAMPLING_ERROR_FRACTION
}

/// Segments needed to keep a closed loop within the view-relative tolerance.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "The segment count is clamped into a small bounded range."
)]
fn closed_segments(semi_major: f64, tolerance: f64) -> u32 {
    // A chord subtending angle `dtheta` departs from the curve by about
    // `semi_major * dtheta^2 / 8`.
    let needed = PI * (semi_major / (2.0 * tolerance)).sqrt().ceil();
    (needed as u32).clamp(CLOSED_SEGMENTS, MAX_CLOSED_SEGMENTS)
}

fn sample_closed(
    center: RealAffinePoint,
    semi_x: f64,
    semi_y: f64,
    rotation: f64,
    view: AffineView,
) -> Vec<RealAffinePoint> {
    let segments = closed_segments(semi_x.abs().max(semi_y.abs()), sampling_tolerance(view));
    (0..=segments)
        .map(|index| {
            let angle = TAU * f64::from(index) / f64::from(segments);
            offset(center, rotation, semi_x * angle.cos(), semi_y * angle.sin())
        })
        .collect()
}

/// Samples both branches of a hyperbola inside a view.
fn sample_hyperbola(
    hyperbola: AffineHyperbola,
    view: AffineView,
    radius: f64,
    tolerance: f64,
) -> Vec<Vec<RealAffinePoint>> {
    // The branch parameters are local to the center, so bound them
    // by the view disk around that center, not around the origin.
    let local =
        radius + (view.center.x - hyperbola.center.x).hypot(view.center.y - hyperbola.center.y);
    let t_max_x = (local / hyperbola.semi_transverse).max(1.0).acosh();
    let t_max_y = (local / hyperbola.semi_conjugate).max(0.0).asinh();
    let t_max = t_max_x.min(t_max_y);
    [-1.0, 1.0]
        .into_iter()
        .map(|sign| {
            sample_open(
                t_max,
                |t| {
                    let local_x = sign * hyperbola.semi_transverse * t.cosh();
                    let local_y = hyperbola.semi_conjugate * t.sinh();
                    offset(hyperbola.center, hyperbola.rotation, local_x, local_y)
                },
                tolerance,
            )
        })
        .collect()
}

/// Samples a parabola inside a view.
fn sample_parabola(
    parabola: AffineParabola,
    view: AffineView,
    radius: f64,
    tolerance: f64,
) -> Vec<RealAffinePoint> {
    let local =
        radius + (view.center.x - parabola.vertex.x).hypot(view.center.y - parabola.vertex.y);
    let t_max = (local / parabola.focal_length)
        .sqrt()
        .min(local / (2.0 * parabola.focal_length));
    sample_open(
        t_max,
        |t| {
            let local_x = parabola.focal_length * t * t;
            let local_y = 2.0 * parabola.focal_length * t;
            offset(parabola.vertex, parabola.rotation, local_x, local_y)
        },
        tolerance,
    )
}

/// Samples one open branch, refining until each chord is within `tolerance`.
fn sample_open(
    t_max: f64,
    point: impl Fn(f64) -> RealAffinePoint,
    tolerance: f64,
) -> Vec<RealAffinePoint> {
    let start = point(-t_max);
    let mut points = vec![start];
    sample_arc(
        &point,
        start,
        -t_max,
        point(t_max),
        t_max,
        tolerance,
        OPEN_REFINEMENT_DEPTH,
        &mut points,
    );
    points
}

/// Appends the end point of `[start, end]`, subdividing while the chord
/// departs from the curve by more than `tolerance`.
#[allow(
    clippy::too_many_arguments,
    reason = "The recursion carries the fixed interval endpoints and the output buffer."
)]
fn sample_arc(
    point: &impl Fn(f64) -> RealAffinePoint,
    start: RealAffinePoint,
    start_parameter: f64,
    end: RealAffinePoint,
    end_parameter: f64,
    tolerance: f64,
    depth: u32,
    points: &mut Vec<RealAffinePoint>,
) {
    let middle_parameter = f64::midpoint(start_parameter, end_parameter);
    let middle = point(middle_parameter);
    if depth == 0
        || segment_distance((middle.x, middle.y), (start.x, start.y), (end.x, end.y)) <= tolerance
    {
        points.push(end);
        return;
    }
    sample_arc(
        point,
        start,
        start_parameter,
        middle,
        middle_parameter,
        tolerance,
        depth - 1,
        points,
    );
    sample_arc(
        point,
        middle,
        middle_parameter,
        end,
        end_parameter,
        tolerance,
        depth - 1,
        points,
    );
}

/// Euclidean distance from a point to a segment.
fn segment_distance(point: (f64, f64), start: (f64, f64), end: (f64, f64)) -> f64 {
    let (dx, dy) = (end.0 - start.0, end.1 - start.1);
    let length_squared = dx * dx + dy * dy;
    if length_squared <= f64::EPSILON {
        return (point.0 - start.0).hypot(point.1 - start.1);
    }
    let parameter =
        (((point.0 - start.0) * dx + (point.1 - start.1) * dy) / length_squared).clamp(0.0, 1.0);
    (point.0 - (start.0 + parameter * dx)).hypot(point.1 - (start.1 + parameter * dy))
}

/// A long segment of an affine line covering the view.
fn sample_line(line: crate::RealAffineLine, view: AffineView) -> Vec<RealAffinePoint> {
    let distance = line.a * view.center.x + line.b * view.center.y + line.c;
    let foot = RealAffinePoint {
        x: view.center.x - distance * line.a,
        y: view.center.y - distance * line.b,
    };
    let reach = view.radius() + view.center.x.abs().hypot(view.center.y.abs());
    let direction = (-line.b, line.a);
    vec![
        RealAffinePoint {
            x: foot.x - reach * direction.0,
            y: foot.y - reach * direction.1,
        },
        RealAffinePoint {
            x: foot.x + reach * direction.0,
            y: foot.y + reach * direction.1,
        },
    ]
}

fn offset(origin: RealAffinePoint, rotation: f64, x: f64, y: f64) -> RealAffinePoint {
    let (sin, cos) = rotation.sin_cos();
    RealAffinePoint {
        x: origin.x + x * cos - y * sin,
        y: origin.y + x * sin + y * cos,
    }
}
