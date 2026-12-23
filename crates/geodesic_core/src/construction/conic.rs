//! General projective conics: construction, center, affine classification,
//! and parametric sampling.

use super::object::normalized_real_coefficients;
use super::{AffineCircle, ComplexProjectiveConic, ConicRenderability};
use crate::{
    ComplexCoordinate, LocusParameter, ProjectiveError, ProjectivePoint, RealAffinePoint,
    Renderability, STANDARD_PRECISION, real_affine_point,
};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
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

impl ComplexProjectiveConic {
    /// The unique conic through five points in general position.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateConic`] when the points do not
    /// determine a unique conic.
    pub(crate) fn through_five_points(
        points: [ProjectivePoint; 5],
    ) -> Result<Self, ProjectiveError> {
        let rows = points.map(|point| {
            let [x, y, z] = point.coordinates();
            [x * x, x * y, y * y, x * z, y * z, z * z]
        });
        let coefficients = null_vector(rows).ok_or(ProjectiveError::DegenerateConic)?;
        Ok(Self { coefficients })
    }

    /// The ellipse with the given foci passing through a point.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::NonRealAffinePoint`] for non-real input and
    /// [`ProjectiveError::DegenerateConic`] when the foci or point do not
    /// determine a non-degenerate ellipse.
    pub(crate) fn ellipse_foci_point(
        first_focus: ProjectivePoint,
        second_focus: ProjectivePoint,
        point: ProjectivePoint,
    ) -> Result<Self, ProjectiveError> {
        let first = real_affine_point(first_focus)?;
        let second = real_affine_point(second_focus)?;
        let point = real_affine_point(point)?;
        let focal = first.distance_to(second);
        if focal <= STANDARD_PRECISION {
            return Err(ProjectiveError::DegenerateConic);
        }
        let semi_major = f64::midpoint(point.distance_to(first), point.distance_to(second));
        let semi_minor_squared = semi_major * semi_major - (focal / 2.0) * (focal / 2.0);
        if semi_major <= focal / 2.0 + STANDARD_PRECISION
            || semi_minor_squared <= STANDARD_PRECISION
        {
            return Err(ProjectiveError::DegenerateConic);
        }
        Ok(centered_axes_conic(
            midpoint(first, second),
            direction(first, second),
            semi_major,
            semi_minor_squared.sqrt(),
            1.0,
        ))
    }

    /// The hyperbola with the given foci passing through a point.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::NonRealAffinePoint`] for non-real input and
    /// [`ProjectiveError::DegenerateConic`] when the foci or point do not
    /// determine a non-degenerate hyperbola.
    pub(crate) fn hyperbola_foci_point(
        first_focus: ProjectivePoint,
        second_focus: ProjectivePoint,
        point: ProjectivePoint,
    ) -> Result<Self, ProjectiveError> {
        let first = real_affine_point(first_focus)?;
        let second = real_affine_point(second_focus)?;
        let point = real_affine_point(point)?;
        let focal = first.distance_to(second);
        if focal <= STANDARD_PRECISION {
            return Err(ProjectiveError::DegenerateConic);
        }
        let semi_transverse = (point.distance_to(first) - point.distance_to(second)).abs() / 2.0;
        let semi_conjugate_squared =
            (focal / 2.0) * (focal / 2.0) - semi_transverse * semi_transverse;
        if semi_transverse <= STANDARD_PRECISION || semi_conjugate_squared <= STANDARD_PRECISION {
            return Err(ProjectiveError::DegenerateConic);
        }
        Ok(centered_axes_conic(
            midpoint(first, second),
            direction(first, second),
            semi_transverse,
            semi_conjugate_squared.sqrt(),
            -1.0,
        ))
    }

    /// The parabola with a focus and a directrix.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::NonRealAffinePoint`] for a non-real focus,
    /// [`ProjectiveError::NonRealAffineLine`] for a non-real directrix, and
    /// [`ProjectiveError::DegenerateConic`] when the focus lies on it.
    #[allow(
        clippy::many_single_char_names,
        reason = "The names mirror the homogeneous conic equation."
    )]
    pub(crate) fn parabola_focus_directrix(
        focus: ProjectivePoint,
        directrix: crate::ProjectiveLine,
    ) -> Result<Self, ProjectiveError> {
        let focus = real_affine_point(focus)?;
        let Renderability::Renderable(directrix) = directrix.renderability() else {
            return Err(ProjectiveError::NonRealAffineLine);
        };
        let distance = directrix.a * focus.x + directrix.b * focus.y + directrix.c;
        if distance.abs() <= STANDARD_PRECISION {
            return Err(ProjectiveError::DegenerateConic);
        }
        let (nx, ny) = (directrix.a, directrix.b);
        let a = 1.0 - nx * nx;
        let b = -2.0 * nx * ny;
        let c = 1.0 - ny * ny;
        let d = -2.0 * focus.x - 2.0 * directrix.c * nx;
        let e = -2.0 * focus.y - 2.0 * directrix.c * ny;
        let f = focus.x * focus.x + focus.y * focus.y - directrix.c * directrix.c;
        Ok(Self::normalized(
            [a, b, c, d, e, f].map(ComplexCoordinate::from),
        ))
    }

    /// Builds a conic from coefficients with a canonical projective scale.
    fn normalized(coefficients: [ComplexCoordinate; 6]) -> Self {
        let pivot = coefficients
            .iter()
            .copied()
            .max_by(|left, right| left.norm().total_cmp(&right.norm()))
            .filter(|pivot| pivot.norm() > 0.0)
            .unwrap_or_else(|| ComplexCoordinate::new(1.0, 0.0));
        Self {
            coefficients: coefficients.map(|value| value / pivot),
        }
    }

    /// Returns a point on the conic for a locus parameter.
    ///
    /// Circles keep the polar-angle parameterization. Other conics use a
    /// rational parameterization from a canonical smooth point, so one real
    /// parameter covers the whole real locus apart from one point.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError`] when the conic has no usable point or the
    /// parameter maps to an undefined point.
    pub fn point_at_locus_parameter(
        &self,
        parameter: LocusParameter,
    ) -> Result<ProjectivePoint, ProjectiveError> {
        self.locus_parameterization()?.point(parameter.value())
    }

    /// Prepares the locus parameterization for repeated evaluation.
    ///
    /// This resolves the circle-angle or rational-line-pencil form once, so
    /// cursor tracking can evaluate many parameters without rebuilding it.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError`] when the conic has no usable point for a
    /// parameterization.
    pub fn locus_parameterization(&self) -> Result<LocusParameterization, ProjectiveError> {
        let kind = match self.angle_parameterization() {
            Ok(kind) => kind,
            Err(ProjectiveError::UnsupportedConicParameterization) => {
                return self.rational_parameterization();
            }
            Err(error) => return Err(error),
        };
        Ok(LocusParameterization { kind })
    }

    /// The polar-angle form around the (possibly complex) circle center.
    #[allow(
        clippy::many_single_char_names,
        reason = "The coefficient names mirror the homogeneous conic equation."
    )]
    fn angle_parameterization(&self) -> Result<LocusParameterizationKind, ProjectiveError> {
        let [a, b, c, d, e, f] = normalized_real_coefficients(self.coefficients)
            .ok_or(ProjectiveError::UnsupportedConicParameterization)?;
        if a.norm() <= STANDARD_PRECISION {
            return Err(ProjectiveError::UnsupportedConicParameterization);
        }
        let unit = ComplexCoordinate::new(1.0, 0.0);
        let b = b / a;
        let c = c / a;
        let d = d / a;
        let e = e / a;
        let f = f / a;
        if b.norm() > STANDARD_PRECISION || (c - unit).norm() > STANDARD_PRECISION {
            return Err(ProjectiveError::UnsupportedConicParameterization);
        }
        let center_x = -d / 2.0;
        let center_y = -e / 2.0;
        let radius = (center_x * center_x + center_y * center_y - f).sqrt();
        Ok(LocusParameterizationKind::Angle {
            center_x,
            center_y,
            radius,
        })
    }

    /// Rational parameterization from a smooth point and a line pencil.
    #[allow(
        clippy::many_single_char_names,
        reason = "The names mirror the homogeneous conic equation."
    )]
    fn rational_parameterization(&self) -> Result<LocusParameterization, ProjectiveError> {
        let anchor = super::intersection::point_on_conic(*self)?;
        let (line_zero, line_one) = super::intersection::two_lines_through(anchor)?;
        let [a, b, c, d, e, f] = self.coefficients;
        let half = ComplexCoordinate::new(0.5, 0.0);
        let matrix = [
            [a, half * b, half * d],
            [half * b, c, half * e],
            [half * d, half * e, f],
        ];
        Ok(LocusParameterization {
            kind: LocusParameterizationKind::Rational(Box::new(RationalLocus {
                anchor: anchor.coordinates(),
                line_zero: line_zero.coefficients(),
                line_one: line_one.coefficients(),
                matrix,
            })),
        })
    }

    /// Returns the conic center, or its point at infinity for a parabola.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateConic`] when the center is not
    /// uniquely defined.
    #[allow(
        clippy::many_single_char_names,
        reason = "The names mirror the homogeneous conic equation."
    )]
    pub fn center(&self) -> Result<ProjectivePoint, ProjectiveError> {
        let [a, b, c, d, e, _] = self.coefficients;
        let half_b = b / 2.0;
        let half_d = d / 2.0;
        let half_e = e / 2.0;
        let determinant = a * c - half_b * half_b;
        if determinant.norm() > STANDARD_PRECISION {
            let x = (-half_d * c + half_b * half_e) / determinant;
            let y = (-a * half_e + half_b * half_d) / determinant;
            return ProjectivePoint::new(x, y, ComplexCoordinate::new(1.0, 0.0))
                .map_err(|_| ProjectiveError::DegenerateConic);
        }
        let zero = ComplexCoordinate::new(0.0, 0.0);
        let one = ComplexCoordinate::new(1.0, 0.0);
        let (x, y) = if half_b.norm() > STANDARD_PRECISION {
            (half_b, -a)
        } else if a.norm() > STANDARD_PRECISION {
            (zero, one)
        } else {
            (one, zero)
        };
        ProjectivePoint::new(x, y, zero).map_err(|_| ProjectiveError::DegenerateConic)
    }

    /// Classifies the supported real affine locus of this conic.
    #[allow(
        clippy::many_single_char_names,
        reason = "The names mirror the homogeneous conic equation."
    )]
    #[must_use]
    pub fn renderability(&self) -> ConicRenderability {
        let [a, b, c, d, e, f] = match self.real_coefficients() {
            Ok(values) => values,
            Err(classification) => return classification,
        };
        let (determinant_quadratic, determinant_full) = conic_determinants([a, b, c, d, e, f]);
        if determinant_quadratic.abs() <= STANDARD_PRECISION {
            return degenerate_renderability([a, b, c, d, e, f], determinant_full);
        }
        central_renderability([a, b, c, d, e, f], determinant_quadratic)
    }

    /// Returns the conic coefficients when they are real within tolerance, or
    /// the classification that explains why they are not.
    #[allow(
        clippy::many_single_char_names,
        reason = "The names mirror the homogeneous conic equation."
    )]
    fn real_coefficients(&self) -> Result<[f64; 6], ConicRenderability> {
        let Some(values) = normalized_real_coefficients(self.coefficients) else {
            return Err(ConicRenderability::NumericallyUncertain);
        };
        let residual = values
            .iter()
            .map(|value| value.im.abs())
            .fold(0.0_f64, f64::max);
        if residual > crate::projective::REALITY_AMBIGUITY_LIMIT {
            return Err(ConicRenderability::NonReal);
        }
        if residual > STANDARD_PRECISION {
            return Err(ConicRenderability::NumericallyUncertain);
        }
        let [a, b, c, d, e, f] = values.map(|value| value.re);
        if [a, b, c, d, e, f].iter().all(|value| value.is_finite()) {
            Ok([a, b, c, d, e, f])
        } else {
            Err(ConicRenderability::NumericallyUncertain)
        }
    }
}

/// Returns the quadratic and full determinant of a conic.
#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn conic_determinants([a, b, c, d, e, f]: [f64; 6]) -> (f64, f64) {
    let half_b = b / 2.0;
    (
        a * c - half_b * half_b,
        determinant_real([
            [a, half_b, d / 2.0],
            [half_b, c, e / 2.0],
            [d / 2.0, e / 2.0, f],
        ]),
    )
}

/// Classifies a conic with a singular quadratic part.
#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn degenerate_renderability(
    [a, b, c, d, e, f]: [f64; 6],
    determinant_full: f64,
) -> ConicRenderability {
    if determinant_full.abs() <= STANDARD_PRECISION {
        parallel_line_renderability(a, b, c, d, e, f)
    } else {
        parabola_renderability(a, b, c, d, e, f)
    }
}

/// Classifies a conic with a nonsingular quadratic part.
#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn central_renderability(
    [a, b, c, d, e, f]: [f64; 6],
    determinant_quadratic: f64,
) -> ConicRenderability {
    let (center, constant) = quadratic_center([a, b, c, d, e, f], determinant_quadratic);
    let (theta, first, second) = eigen(a, b, c);
    if determinant_quadratic > 0.0 {
        return ellipse_renderability(center, constant, theta, first, second);
    }
    if constant.abs() <= STANDARD_PRECISION {
        return intersecting_line_renderability(center, theta, first, second);
    }
    hyperbola_renderability(center, constant, theta, first, second)
}

/// Center of a conic and its translated constant term.
#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn quadratic_center([a, b, c, d, e, f]: [f64; 6], determinant: f64) -> (RealAffinePoint, f64) {
    let half_b = b / 2.0;
    let center_x = (-(d / 2.0) * c + half_b * (e / 2.0)) / determinant;
    let center_y = (-a * (e / 2.0) + half_b * (d / 2.0)) / determinant;
    let center = RealAffinePoint {
        x: center_x,
        y: center_y,
    };
    let constant = -((d / 2.0) * center_x + (e / 2.0) * center_y) - f;
    (center, constant)
}

/// Classifies an ellipse, a circle, or an imaginary ellipse.
fn ellipse_renderability(
    center: RealAffinePoint,
    constant: f64,
    theta: f64,
    first: f64,
    second: f64,
) -> ConicRenderability {
    if constant.abs() <= STANDARD_PRECISION {
        return ConicRenderability::Renderable(AffineConic::Point(center));
    }
    // The conic equation is defined up to scale: orient it so that the
    // translated constant is positive.
    let orientation = if constant < 0.0 { -1.0 } else { 1.0 };
    let constant = constant * orientation;
    let first = first * orientation;
    let second = second * orientation;
    if first <= STANDARD_PRECISION || second <= STANDARD_PRECISION {
        return ConicRenderability::NoRealPoints;
    }
    let first_axis = (constant / first).sqrt();
    let second_axis = (constant / second).sqrt();
    let relative = (first - second).abs() / first.abs().max(second.abs()).max(1.0);
    if relative <= STANDARD_PRECISION {
        return ConicRenderability::Renderable(AffineConic::Circle(AffineCircle {
            center,
            radius: first_axis,
        }));
    }
    let (semi_major, semi_minor, rotation) = if first <= second {
        (first_axis, second_axis, theta)
    } else {
        (second_axis, first_axis, theta + FRAC_PI_2)
    };
    ConicRenderability::Renderable(AffineConic::Ellipse(AffineEllipse {
        center,
        semi_major,
        semi_minor,
        rotation: axis_angle(rotation),
    }))
}

/// Classifies a hyperbola.
fn hyperbola_renderability(
    center: RealAffinePoint,
    constant: f64,
    theta: f64,
    first: f64,
    second: f64,
) -> ConicRenderability {
    let first_is_transverse = first * constant > 0.0;
    let transverse = if first_is_transverse { first } else { second };
    let other = if first_is_transverse { second } else { first };
    let rotation = if first_is_transverse {
        theta
    } else {
        theta + FRAC_PI_2
    };
    if transverse.abs() <= STANDARD_PRECISION || other.abs() <= STANDARD_PRECISION {
        return ConicRenderability::Degenerate;
    }
    ConicRenderability::Renderable(AffineConic::Hyperbola(AffineHyperbola {
        center,
        semi_transverse: (constant.abs() / transverse.abs()).sqrt(),
        semi_conjugate: (constant.abs() / other.abs()).sqrt(),
        rotation: axis_angle(rotation),
    }))
}

/// Principal-axis frame of a conic's quadratic part.
struct AxisFrame {
    /// Orientation of the principal axis.
    axis: f64,
    /// Orientation perpendicular to `axis`.
    perpendicular: f64,
    /// Eigenvalue along `axis`.
    lambda: f64,
    /// Linear coefficient along `axis`.
    linear_axis: f64,
    /// Linear coefficient along `perpendicular`.
    linear_perpendicular: f64,
}

#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn axis_frame(a: f64, b: f64, c: f64, d: f64, e: f64) -> AxisFrame {
    let (theta, first, second) = eigen(a, b, c);
    let (axis, lambda, perpendicular) = if first.abs() <= second.abs() {
        (theta, second, theta + FRAC_PI_2)
    } else {
        (theta + FRAC_PI_2, first, theta)
    };
    let (axis_sin, axis_cos) = axis.sin_cos();
    let (perpendicular_sin, perpendicular_cos) = perpendicular.sin_cos();
    AxisFrame {
        axis,
        perpendicular,
        lambda,
        linear_axis: d * axis_cos + e * axis_sin,
        linear_perpendicular: d * perpendicular_cos + e * perpendicular_sin,
    }
}

#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn parabola_renderability(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> ConicRenderability {
    let AxisFrame {
        axis,
        perpendicular,
        lambda,
        linear_axis,
        linear_perpendicular,
    } = axis_frame(a, b, c, d, e);
    if lambda.abs() <= STANDARD_PRECISION || linear_axis.abs() <= STANDARD_PRECISION {
        return ConicRenderability::Degenerate;
    }
    let (axis_sin, axis_cos) = axis.sin_cos();
    let (perpendicular_sin, perpendicular_cos) = perpendicular.sin_cos();
    let vertex_x = -linear_perpendicular / (2.0 * lambda);
    let vertex_y =
        -(f - linear_perpendicular * linear_perpendicular / (4.0 * lambda)) / linear_axis;
    let signed_focal = -linear_axis / (4.0 * lambda);
    if !signed_focal.is_finite() || signed_focal.abs() <= STANDARD_PRECISION {
        return ConicRenderability::Degenerate;
    }
    let rotation = if signed_focal > 0.0 { axis } else { axis + PI };
    ConicRenderability::Renderable(AffineConic::Parabola(AffineParabola {
        vertex: RealAffinePoint {
            x: vertex_x * perpendicular_cos + vertex_y * axis_cos,
            y: vertex_x * perpendicular_sin + vertex_y * axis_sin,
        },
        focal_length: signed_focal.abs(),
        rotation: direction_angle(rotation),
    }))
}

/// Folds an axis orientation into `[0, π)`.
fn axis_angle(angle: f64) -> f64 {
    angle.rem_euclid(PI)
}

/// Folds an opening direction into `[0, 2π)`.
fn direction_angle(angle: f64) -> f64 {
    angle.rem_euclid(TAU)
}

/// Classifies a singular conic whose quadratic part has rank one.
///
/// The locus is a pair of parallel lines, a double line, or empty.
#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn parallel_line_renderability(
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
) -> ConicRenderability {
    let AxisFrame {
        lambda,
        linear_axis,
        linear_perpendicular,
        perpendicular,
        ..
    } = axis_frame(a, b, c, d, e);
    if lambda.abs() <= STANDARD_PRECISION {
        return ConicRenderability::Degenerate;
    }
    let (perpendicular_sin, perpendicular_cos) = perpendicular.sin_cos();
    let scale = linear_perpendicular
        .abs()
        .max(lambda.abs())
        .max(f.abs())
        .max(1.0);
    if linear_axis.abs() > STANDARD_PRECISION * scale {
        return parabola_renderability(a, b, c, d, e, f);
    }
    let discriminant = linear_perpendicular * linear_perpendicular - 4.0 * lambda * f;
    let tolerance = STANDARD_PRECISION * scale * scale;
    if discriminant < -tolerance {
        return ConicRenderability::NoRealPoints;
    }
    if discriminant.abs() <= tolerance {
        let offset = -linear_perpendicular / (2.0 * lambda);
        return ConicRenderability::Renderable(AffineConic::DoubleLine(line_from_normal(
            perpendicular_cos,
            perpendicular_sin,
            offset,
        )));
    }
    let root = discriminant.sqrt();
    let first_offset = (-linear_perpendicular - root) / (2.0 * lambda);
    let second_offset = (-linear_perpendicular + root) / (2.0 * lambda);
    ConicRenderability::Renderable(AffineConic::LinePair(AffineLinePair {
        first: line_from_normal(perpendicular_cos, perpendicular_sin, first_offset),
        second: line_from_normal(perpendicular_cos, perpendicular_sin, second_offset),
    }))
}

/// Splits a singular central conic into its two real line components.
fn intersecting_line_renderability(
    center: RealAffinePoint,
    theta: f64,
    first: f64,
    second: f64,
) -> ConicRenderability {
    let (positive, positive_angle) = if first > 0.0 {
        (first, theta)
    } else {
        (second, theta + FRAC_PI_2)
    };
    let negative = if first > 0.0 { second } else { first };
    if positive <= STANDARD_PRECISION || negative >= -STANDARD_PRECISION {
        return ConicRenderability::Degenerate;
    }
    let root_positive = positive.sqrt();
    let root_negative = (-negative).sqrt();
    let (positive_sin, positive_cos) = positive_angle.sin_cos();
    let (negative_sin, negative_cos) = (positive_angle + FRAC_PI_2).sin_cos();
    let line = |sign: f64| {
        let normal_x = root_positive * positive_cos + sign * root_negative * negative_cos;
        let normal_y = root_positive * positive_sin + sign * root_negative * negative_sin;
        let length = normal_x.hypot(normal_y);
        let (normal_x, normal_y) = (normal_x / length, normal_y / length);
        crate::RealAffineLine {
            a: normal_x,
            b: normal_y,
            c: -(normal_x * center.x + normal_y * center.y),
        }
    };
    ConicRenderability::Renderable(AffineConic::LinePair(AffineLinePair {
        first: line(1.0),
        second: line(-1.0),
    }))
}

fn line_from_normal(normal_x: f64, normal_y: f64, offset: f64) -> crate::RealAffineLine {
    crate::RealAffineLine {
        a: normal_x,
        b: normal_y,
        c: -offset,
    }
}

/// Returns `(theta, lambda1, lambda2)` for `A = [[a, b/2], [b/2, c]]`.
///
/// The first eigenvector is `(cos theta, sin theta)` with eigenvalue
/// `lambda1`; the second is perpendicular with `lambda2`.
fn eigen(a: f64, b: f64, c: f64) -> (f64, f64, f64) {
    let half_b = b / 2.0;
    let theta = 0.5 * (2.0 * half_b).atan2(a - c);
    let (sin, cos) = theta.sin_cos();
    let first = a * cos * cos + 2.0 * half_b * cos * sin + c * sin * sin;
    let second = a * sin * sin - 2.0 * half_b * cos * sin + c * cos * cos;
    (theta, first, second)
}

fn determinant_real(matrix: [[f64; 3]; 3]) -> f64 {
    matrix[0][0] * (matrix[1][1] * matrix[2][2] - matrix[1][2] * matrix[2][1])
        - matrix[0][1] * (matrix[1][0] * matrix[2][2] - matrix[1][2] * matrix[2][0])
        + matrix[0][2] * (matrix[1][0] * matrix[2][1] - matrix[1][1] * matrix[2][0])
}

fn midpoint(first: RealAffinePoint, second: RealAffinePoint) -> RealAffinePoint {
    RealAffinePoint {
        x: f64::midpoint(first.x, second.x),
        y: f64::midpoint(first.y, second.y),
    }
}

fn direction(first: RealAffinePoint, second: RealAffinePoint) -> f64 {
    (second.y - first.y).atan2(second.x - first.x)
}

/// Builds `± x²/a² + y²/b² = 1` rotated by the direction between two points.
#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn centered_axes_conic(
    center: RealAffinePoint,
    rotation: f64,
    semi_x: f64,
    semi_y: f64,
    sign: f64,
) -> ComplexProjectiveConic {
    let (sine, cosine) = rotation.sin_cos();
    let inverse_x = 1.0 / (semi_x * semi_x);
    let inverse_y = sign / (semi_y * semi_y);
    let a = inverse_x * cosine * cosine + inverse_y * sine * sine;
    let b = 2.0 * (inverse_x - inverse_y) * cosine * sine;
    let c = inverse_x * sine * sine + inverse_y * cosine * cosine;
    let d = -2.0 * (a * center.x + (b / 2.0) * center.y);
    let e = -2.0 * ((b / 2.0) * center.x + c * center.y);
    let f = a * center.x * center.x + b * center.x * center.y + c * center.y * center.y - 1.0;
    ComplexProjectiveConic::normalized([a, b, c, d, e, f].map(ComplexCoordinate::from))
}

/// Returns a non-zero vector in the null space of a full-rank `5 × 6` matrix.
fn null_vector(mut rows: [[ComplexCoordinate; 6]; 5]) -> Option<[ComplexCoordinate; 6]> {
    let mut pivots = Vec::new();
    let mut pivot_row = 0;
    for column in 0..6 {
        let Some(column) = eliminate_column(&mut rows, column, pivot_row) else {
            continue;
        };
        pivots.push(column);
        pivot_row += 1;
        if pivot_row == 5 {
            break;
        }
    }
    if pivot_row < 5 {
        return None;
    }
    let free = (0..6).find(|column| !pivots.contains(column))?;
    let mut solution = [ComplexCoordinate::new(0.0, 0.0); 6];
    solution[free] = ComplexCoordinate::new(1.0, 0.0);
    for (row, column) in pivots.iter().enumerate() {
        solution[*column] = -rows[row][free];
    }
    let pivot = solution
        .iter()
        .copied()
        .max_by(|left, right| left.norm().total_cmp(&right.norm()))?;
    (pivot.norm() > 0.0).then(|| solution.map(|value| value / pivot))
}

/// Normalizes one pivot column and eliminates it from the other rows,
/// returning the column index when it held a pivot.
fn eliminate_column(
    rows: &mut [[ComplexCoordinate; 6]; 5],
    column: usize,
    pivot_row: usize,
) -> Option<usize> {
    let (best, norm) = (pivot_row..5)
        .map(|row| (row, rows[row][column].norm()))
        .max_by(|left, right| left.1.total_cmp(&right.1))?;
    if norm <= STANDARD_PRECISION {
        return None;
    }
    rows.swap(pivot_row, best);
    let pivot = rows[pivot_row][column];
    for value in &mut rows[pivot_row] {
        *value /= pivot;
    }
    eliminate_from_other_rows(rows, column, pivot_row);
    Some(column)
}

/// Subtracts the normalized pivot row from every other row.
fn eliminate_from_other_rows(
    rows: &mut [[ComplexCoordinate; 6]; 5],
    column: usize,
    pivot_row: usize,
) {
    for row in 0..5 {
        if row == pivot_row {
            continue;
        }
        let factor = rows[row][column];
        if factor.norm() == 0.0 {
            continue;
        }
        let pivot_values = rows[pivot_row];
        for (value, pivot) in rows[row].iter_mut().zip(pivot_values) {
            *value -= factor * pivot;
        }
    }
}

/// A conic's locus parameterization, prepared for repeated evaluation.
///
/// [`ComplexProjectiveConic::locus_parameterization`] resolves the circle-angle
/// or rational-line-pencil form once; [`Self::point`] then evaluates parameters
/// cheaply.
#[derive(Clone, Debug)]
pub struct LocusParameterization {
    kind: LocusParameterizationKind,
}

#[derive(Clone, Debug)]
enum LocusParameterizationKind {
    /// Polar-angle form around a possibly complex circle center.
    Angle {
        center_x: ComplexCoordinate,
        center_y: ComplexCoordinate,
        radius: ComplexCoordinate,
    },
    /// Rational form from a smooth point and a line pencil.
    Rational(Box<RationalLocus>),
}

/// The fixed data of a rational conic parameterization.
#[derive(Clone, Debug)]
struct RationalLocus {
    anchor: [ComplexCoordinate; 3],
    line_zero: [ComplexCoordinate; 3],
    line_one: [ComplexCoordinate; 3],
    matrix: [[ComplexCoordinate; 3]; 3],
}

impl LocusParameterization {
    /// Returns the conic point at `parameter`.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError`] when the parameter maps to an undefined
    /// point.
    pub fn point(&self, parameter: ComplexCoordinate) -> Result<ProjectivePoint, ProjectiveError> {
        match &self.kind {
            LocusParameterizationKind::Angle {
                center_x,
                center_y,
                radius,
            } => {
                let (sin, cos) = (parameter.sin(), parameter.cos());
                ProjectivePoint::new(
                    *center_x + *radius * cos,
                    *center_y + *radius * sin,
                    ComplexCoordinate::new(1.0, 0.0),
                )
            }
            LocusParameterizationKind::Rational(rational) => rational.point(parameter),
        }
    }
}

impl RationalLocus {
    fn point(&self, parameter: ComplexCoordinate) -> Result<ProjectivePoint, ProjectiveError> {
        let Self {
            anchor,
            line_zero,
            line_one,
            matrix,
        } = self;
        let zero = ComplexCoordinate::new(0.0, 0.0);
        let direction = [
            line_zero[1] + parameter * line_one[1],
            -(line_zero[0] + parameter * line_one[0]),
            zero,
        ];
        let mut linear = zero;
        let mut quadratic = zero;
        for row in 0..3 {
            for column in 0..3 {
                linear += anchor[row] * matrix[row][column] * direction[column];
                quadratic += direction[row] * matrix[row][column] * direction[column];
            }
        }
        if quadratic.norm() > STANDARD_PRECISION {
            let scale = -2.0 * linear / quadratic;
            return ProjectivePoint::new(
                anchor[0] + scale * direction[0],
                anchor[1] + scale * direction[1],
                anchor[2] + scale * direction[2],
            )
            .map_err(|_| ProjectiveError::IntersectionBranchMissing);
        }
        ProjectivePoint::new(direction[0], direction[1], direction[2])
            .map_err(|_| ProjectiveError::UndefinedInfinityPoint)
    }
}

#[cfg(test)]
mod tests {
    use num_complex::Complex64;

    use super::*;
    use crate::{AffineConic, ConicRenderability};

    fn point(x: f64, y: f64) -> ProjectivePoint {
        ProjectivePoint::real_affine(x, y)
    }

    fn circle(center: (f64, f64), radius: f64) -> ComplexProjectiveConic {
        ComplexProjectiveConic::circle_center_radius(point(center.0, center.1), radius)
            .expect("circle")
    }

    #[test]
    fn five_points_recover_their_circle() {
        let original = circle((1.0, -2.0), 3.0);
        let parameterization = original.locus_parameterization().expect("parameterization");
        let points = [0.0, 1.0, 2.0, 3.0, 4.0].map(|angle| {
            parameterization
                .point(Complex64::new(angle, 0.0))
                .expect("point")
        });
        let rebuilt = ComplexProjectiveConic::through_five_points(points).expect("conic");
        for point in points {
            assert!(rebuilt.is_incident_with(point));
        }
        let ConicRenderability::Renderable(AffineConic::Circle(value)) = rebuilt.renderability()
        else {
            panic!("expected a circle, got {:?}", rebuilt.renderability());
        };
        assert!((value.center.x - 1.0).abs() < 1e-8);
        assert!((value.center.y + 2.0).abs() < 1e-8);
        assert!((value.radius - 3.0).abs() < 1e-8);
    }

    #[test]
    fn foci_and_a_point_define_an_ellipse() {
        let conic = ComplexProjectiveConic::ellipse_foci_point(
            point(-2.0, 0.0),
            point(2.0, 0.0),
            point(0.0, 3.0),
        )
        .expect("ellipse");
        let ConicRenderability::Renderable(AffineConic::Ellipse(ellipse)) = conic.renderability()
        else {
            panic!("expected an ellipse, got {:?}", conic.renderability());
        };
        assert!(ellipse.center.x.abs() < 1e-8 && ellipse.center.y.abs() < 1e-8);
        assert!((ellipse.semi_major - 13.0_f64.sqrt()).abs() < 1e-8);
        assert!((ellipse.semi_minor - 3.0).abs() < 1e-8);
        assert!(ellipse.rotation.abs() < 1e-8);
    }

    #[test]
    fn foci_and_a_point_define_a_hyperbola() {
        let conic = ComplexProjectiveConic::hyperbola_foci_point(
            point(-5.0, 0.0),
            point(5.0, 0.0),
            point(3.0, 0.0),
        )
        .expect("hyperbola");
        let ConicRenderability::Renderable(AffineConic::Hyperbola(hyperbola)) =
            conic.renderability()
        else {
            panic!("expected a hyperbola, got {:?}", conic.renderability());
        };
        assert!(hyperbola.center.x.abs() < 1e-8 && hyperbola.center.y.abs() < 1e-8);
        assert!((hyperbola.semi_transverse - 3.0).abs() < 1e-8);
        assert!((hyperbola.semi_conjugate - 4.0).abs() < 1e-8);
        assert!(hyperbola.rotation.abs() < 1e-8, "{hyperbola:?}");
    }

    #[test]
    fn focus_and_directrix_define_a_parabola() {
        let directrix =
            crate::ProjectiveLine::new(0.0.into(), 1.0.into(), 1.0.into()).expect("directrix");
        let conic = ComplexProjectiveConic::parabola_focus_directrix(point(0.0, 1.0), directrix)
            .expect("parabola");
        let ConicRenderability::Renderable(AffineConic::Parabola(parabola)) = conic.renderability()
        else {
            panic!("expected a parabola, got {:?}", conic.renderability());
        };
        assert!(parabola.vertex.x.abs() < 1e-8 && parabola.vertex.y.abs() < 1e-8);
        assert!((parabola.focal_length - 1.0).abs() < 1e-8);
        assert!((parabola.rotation - std::f64::consts::FRAC_PI_2).abs() < 1e-8);
    }

    #[test]
    fn centers_are_affine_except_for_a_parabola() {
        let circle = circle((1.0, 2.0), 3.0).center().expect("circle center");
        assert!(circle.is_equivalent_to(point(1.0, 2.0)));
        let conic = ComplexProjectiveConic::parabola_focus_directrix(
            point(0.0, 1.0),
            crate::ProjectiveLine::new(0.0.into(), 1.0.into(), 1.0.into()).expect("directrix"),
        )
        .expect("parabola");
        let center = conic.center().expect("center at infinity");
        assert!(matches!(
            center.renderability(),
            crate::Renderability::AtInfinity
        ));
        assert!(center.is_equivalent_to(
            ProjectivePoint::new(0.0.into(), 1.0.into(), 0.0.into()).expect("infinity")
        ));
    }

    #[test]
    fn conic_conic_returns_four_distinct_points() {
        let circle = circle((0.0, 0.0), 2.0);
        let ellipse = ComplexProjectiveConic::ellipse_foci_point(
            point(-1.0, 0.0),
            point(1.0, 0.0),
            point(0.0, 3.0),
        )
        .expect("ellipse");
        let points =
            super::super::intersection::conic_conic(circle, ellipse).expect("intersections");
        assert_eq!(points.len(), 4);
        for point in &points {
            assert!(circle.is_incident_with(*point));
            assert!(ellipse.is_incident_with(*point));
        }
        for (index, point) in points.iter().enumerate() {
            for other in &points[index + 1..] {
                assert!(!point.is_equivalent_to(*other));
            }
        }
    }

    #[test]
    fn an_ellipse_samples_its_axis_endpoint() {
        let conic = AffineConic::Ellipse(AffineEllipse {
            center: RealAffinePoint { x: 1.0, y: 2.0 },
            semi_major: 4.0,
            semi_minor: 2.0,
            rotation: 0.0,
        });
        let polylines = conic.polylines(AffineView {
            center: RealAffinePoint { x: 0.0, y: 0.0 },
            half_width: 10.0,
            half_height: 10.0,
        });
        assert_eq!(polylines.len(), 1);
        let first = polylines[0][0];
        assert!((first.x - 5.0).abs() < 1e-8 && (first.y - 2.0).abs() < 1e-8);
        let last = *polylines[0].last().expect("closed loop");
        assert!((last.x - first.x).abs() < 1e-8 && (last.y - first.y).abs() < 1e-8);
    }

    fn conic(values: [f64; 6]) -> ComplexProjectiveConic {
        ComplexProjectiveConic::normalized(values.map(ComplexCoordinate::from))
    }

    fn line_contains(line: crate::RealAffineLine, x: f64, y: f64) -> bool {
        (line.a * x + line.b * y + line.c).abs() < 1e-8
    }

    #[test]
    fn degenerate_conics_classify_as_lines_or_points() {
        let pair = conic([1.0, 0.0, -1.0, 0.0, 0.0, 0.0]);
        let ConicRenderability::Renderable(AffineConic::LinePair(lines)) = pair.renderability()
        else {
            panic!("expected a line pair, got {:?}", pair.renderability());
        };
        assert!(
            (line_contains(lines.first, 1.0, 1.0) && line_contains(lines.second, 1.0, -1.0))
                || (line_contains(lines.first, 1.0, -1.0) && line_contains(lines.second, 1.0, 1.0)),
        );
        assert!(
            pair.center()
                .expect("center")
                .is_equivalent_to(point(0.0, 0.0)),
        );

        let parallel = conic([1.0, 0.0, 0.0, 0.0, 0.0, -1.0]);
        let ConicRenderability::Renderable(AffineConic::LinePair(lines)) = parallel.renderability()
        else {
            panic!(
                "expected parallel lines, got {:?}",
                parallel.renderability(),
            );
        };
        assert!(
            (line_contains(lines.first, 1.0, 0.0) && line_contains(lines.second, -1.0, 0.0))
                || (line_contains(lines.first, -1.0, 0.0) && line_contains(lines.second, 1.0, 0.0)),
        );

        let double = conic([1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert!(matches!(
            double.renderability(),
            ConicRenderability::Renderable(AffineConic::DoubleLine(_))
        ));

        let isolated = conic([1.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
        let ConicRenderability::Renderable(AffineConic::Point(value)) = isolated.renderability()
        else {
            panic!(
                "expected an isolated point, got {:?}",
                isolated.renderability(),
            );
        };
        assert!(value.x.abs() < 1e-8 && value.y.abs() < 1e-8);
    }

    #[test]
    fn conic_conic_handles_a_degenerate_component() {
        let pair = conic([1.0, 0.0, -1.0, 0.0, 0.0, 0.0]);
        let circle = circle((0.0, 0.0), 1.0);
        let points = super::super::intersection::conic_conic(pair, circle).expect("intersections");
        assert_eq!(points.len(), 4);
        for point in points {
            assert!(circle.is_incident_with(point));
            assert!(pair.is_incident_with(point));
        }
    }
}
