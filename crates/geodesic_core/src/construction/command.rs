use crate::{Label, LocusParameter, ProjectiveLine, ProjectivePoint};

use super::TransformDefinition;

/// A command accepted by the core construction boundary.
#[derive(Clone, Debug, PartialEq)]
pub enum GeoCommand {
    /// Adds a free point.
    AddPoint {
        label: Label,
        point: ProjectivePoint,
    },
    /// Moves an existing free point to a new projective position.
    MovePoint {
        label: Label,
        point: ProjectivePoint,
    },
    /// Moves an existing free line without changing its direction.
    MoveLine { label: Label, line: ProjectiveLine },
    /// Adds a free line.
    AddLine { label: Label, line: ProjectiveLine },
    /// Adds a line derived from two points.
    AddLineThrough {
        label: Label,
        first: Label,
        second: Label,
    },
    /// Adds one tracked branch of an intersection point derived from two loci.
    ///
    /// Branches are numbered from one. Initial ordering puts points contained in
    /// both loci before points outside a bounded locus.
    AddIntersection {
        label: Label,
        first: Label,
        second: Label,
        branch: u32,
    },
    /// Adds numbered intersection branches of two loci in one undo unit.
    AddIntersections {
        labels: Vec<Label>,
        first: Label,
        second: Label,
    },
    /// Adds the n-th surviving solution in the pair's stable remaining view.
    ///
    /// Each excluded point consumes the nearest unconsumed occurrence.
    AddRemainingIntersection {
        label: Label,
        first: Label,
        second: Label,
        excluded: Vec<Label>,
        index: u32,
    },
    /// Adds numbered solutions after excluding points in one
    /// undo unit.
    AddRemainingIntersections {
        labels: Vec<Label>,
        first: Label,
        second: Label,
        excluded: Vec<Label>,
    },
    /// Adds a line parallel to an existing line through an existing point.
    AddParallelThrough {
        label: Label,
        point: Label,
        line: Label,
    },
    /// Adds a Euclidean-affine perpendicular through an existing point.
    AddPerpendicularThrough {
        label: Label,
        point: Label,
        line: Label,
    },
    /// Adds the orthogonal projection of a point onto a supporting line.
    AddPerpendicularFoot {
        label: Label,
        point: Label,
        line: Label,
    },
    /// Adds a segment bounded by two real finite points.
    AddSegment {
        label: Label,
        start: Label,
        end: Label,
    },
    /// Adds a ray starting at one real finite point through another.
    AddRay {
        label: Label,
        origin: Label,
        through: Label,
    },
    /// Adds a vector between two real finite points.
    AddVector {
        label: Label,
        start: Label,
        end: Label,
    },
    /// Adds a complex-projective circle defined by its center and a point.
    AddCircleCenterPoint {
        label: Label,
        center: Label,
        point: Label,
    },
    /// Adds a complex-projective circle defined by two diameter ends.
    AddCircleDiameter {
        label: Label,
        first: Label,
        second: Label,
    },
    /// Adds a complex-projective circle defined by its center and a real radius.
    AddCircleCenterRadius {
        label: Label,
        center: Label,
        radius: f64,
    },
    /// Adds a complex-projective circle through three points.
    AddCircleThreePoints {
        label: Label,
        first: Label,
        second: Label,
        third: Label,
    },
    /// Adds the conic through five points.
    AddConicFivePoints {
        label: Label,
        first: Label,
        second: Label,
        third: Label,
        fourth: Label,
        fifth: Label,
    },
    /// Adds an ellipse from two foci and a point on it.
    AddEllipseFociPoint {
        label: Label,
        first_focus: Label,
        second_focus: Label,
        point: Label,
    },
    /// Adds a hyperbola from two foci and a point on it.
    AddHyperbolaFociPoint {
        label: Label,
        first_focus: Label,
        second_focus: Label,
        point: Label,
    },
    /// Adds a parabola from a focus and a directrix.
    AddParabolaFocusDirectrix {
        label: Label,
        focus: Label,
        directrix: Label,
    },
    /// Adds the center of a conic.
    AddConicCenter { label: Label, conic: Label },
    /// Adds the pole of a line with respect to a conic.
    AddPoleFromLine {
        label: Label,
        line: Label,
        conic: Label,
    },
    /// Adds the polar line of a point with respect to a conic.
    AddPolarFromPoint {
        label: Label,
        point: Label,
        conic: Label,
    },
    /// Adds a conic-to-conic polarity with an explicit output mode.
    AddPolarConic {
        label: Label,
        reference: Label,
        target: Label,
        mode: crate::PolarConicMode,
    },
    /// Adds the tangent line at a point incident with a conic.
    AddTangentAtPoint {
        label: Label,
        point: Label,
        conic: Label,
    },
    /// Adds the contact point of a tangent line and conic.
    AddTangentPoint {
        label: Label,
        tangent: Label,
        conic: Label,
    },
    /// Adds one canonical tangent from a point to a conic.
    AddTangentFromPoint {
        label: Label,
        point: Label,
        conic: Label,
        index: u32,
    },
    /// Adds one canonical common tangent of two conics.
    AddCommonTangent {
        label: Label,
        first: Label,
        second: Label,
        index: u32,
    },
    /// Adds the n-th point/conic tangent after consuming excluded tangent
    /// lines by nearest stable candidate occurrence.
    AddRemainingTangentFromPoint {
        label: Label,
        point: Label,
        conic: Label,
        excluded: Vec<Label>,
        index: u32,
    },
    /// Adds the n-th common tangent after consuming excluded tangent lines by
    /// nearest stable candidate occurrence.
    AddRemainingCommonTangent {
        label: Label,
        first: Label,
        second: Label,
        excluded: Vec<Label>,
        index: u32,
    },
    /// Adds a real-affine circular arc, traversed counterclockwise.
    AddCircularArc {
        label: Label,
        center: Label,
        start: Label,
        end: Label,
    },
    /// Adds a filled real-affine circular sector, traversed counterclockwise.
    AddCircularSector {
        label: Label,
        center: Label,
        start: Label,
        end: Label,
    },
    /// Adds the counterclockwise semicircle from `start` to `end`.
    AddSemicircle {
        label: Label,
        start: Label,
        end: Label,
    },
    /// Adds a filled polygon from ordered point labels, without creating edges.
    AddFilledPolygon { label: Label, vertices: Vec<Label> },
    /// Adds an area measurement dependent on a filled polygon.
    AddPolygonArea { label: Label, polygon: Label },
    /// Adds a dependent translated image of a filled polygon.
    AddTranslatedPolygon {
        label: Label,
        polygon: Label,
        dx: f64,
        dy: f64,
    },
    /// Restores a polygon definition even when its points are currently undefined.
    RestoreFilledPolygon { label: Label, vertices: Vec<Label> },
    /// Adds a counterclockwise regular filled polygon from a directed side.
    AddRegularPolygon {
        label: Label,
        first: Label,
        second: Label,
        sides: u32,
    },
    /// Restores a regular polygon definition even when its points are undefined.
    RestoreRegularPolygon {
        label: Label,
        first: Label,
        second: Label,
        sides: u32,
    },
    /// Adds one vertex point of a regular polygon.
    AddRegularPolygonVertex {
        label: Label,
        polygon: Label,
        index: u32,
    },
    /// Adds a transformed image of another object.
    AddTransformed {
        label: Label,
        object: Label,
        transform: TransformDefinition,
    },
    /// Translates a polygon whose vertices are distinct free real-affine points.
    TranslateFilledPolygon { label: Label, dx: f64, dy: f64 },
    /// Adds the midpoint of two real finite points.
    AddMidpoint {
        label: Label,
        first: Label,
        second: Label,
    },
    /// Adds the barycentric center `u*A + v*B + w*C` of three real finite
    /// points.
    AddTriangleCenter {
        label: Label,
        first: Label,
        second: Label,
        third: Label,
        weights: [f64; 3],
    },
    /// Adds an ETC center evaluated from three ordered vertices.
    AddEtcCenter {
        label: Label,
        id: u32,
        first: Label,
        second: Label,
        third: Label,
    },
    /// Adds an ETC center with an explicit algebraic extraversion.
    AddEtcCenterExtraversion {
        label: Label,
        id: u32,
        first: Label,
        second: Label,
        third: Label,
        mode: crate::Extraversion,
    },
    /// Adds the perpendicular bisector of two real finite points.
    AddPerpendicularBisector {
        label: Label,
        first: Label,
        second: Label,
    },
    /// Adds the internal angle bisector of three real finite points.
    AddAngleBisector {
        label: Label,
        first: Label,
        vertex: Label,
        second: Label,
    },
    /// Adds both angle bisectors of two supporting lines in one undo unit.
    AddLineAngleBisectors {
        first_label: Label,
        second_label: Label,
        first: Label,
        second: Label,
    },
    /// Adds a point constrained to a line, segment, or ray.
    AddPointOnLocus {
        label: Label,
        locus: Label,
        parameter: LocusParameter,
    },
    /// Changes the parameter of a constrained point without leaving its locus.
    MovePointOnLocus {
        label: Label,
        parameter: LocusParameter,
    },
    /// Removes a definition and its evaluated value.
    Remove { label: Label },
}
