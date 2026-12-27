//! Subcommands accepted by `geodesic apply`.

use clap::Subcommand;

#[derive(Subcommand)]
pub(crate) enum Operation {
    AddPoint {
        label: String,
        x: f64,
        y: f64,
    },
    AddComplexPoint {
        label: String,
        x_re: f64,
        x_im: f64,
        y_re: f64,
        y_im: f64,
        z_re: f64,
        z_im: f64,
    },
    AddLineThrough {
        label: String,
        first: String,
        second: String,
    },
    MovePoint {
        label: String,
        x: f64,
        y: f64,
    },
    MoveLine {
        label: String,
        x: f64,
        y: f64,
    },
    AddIntersection {
        label: String,
        first: String,
        second: String,
        /// 1-based intersection branch; defaults to the first.
        branch: Option<u32>,
    },
    AddParallelThrough {
        label: String,
        point: String,
        line: String,
    },
    AddPerpendicularThrough {
        label: String,
        point: String,
        line: String,
    },
    AddPerpendicularFoot {
        label: String,
        point: String,
        line: String,
    },
    AddSegment {
        label: String,
        start: String,
        end: String,
    },
    AddRay {
        label: String,
        origin: String,
        through: String,
    },
    AddVector {
        label: String,
        start: String,
        end: String,
    },
    AddCircleCenterPoint {
        label: String,
        center: String,
        point: String,
    },
    AddCircleDiameter {
        label: String,
        first: String,
        second: String,
    },
    AddCircleCenterRadius {
        label: String,
        center: String,
        radius: f64,
    },
    AddCircleThreePoints {
        label: String,
        first: String,
        second: String,
        third: String,
    },
    AddTangentFromPoint {
        label: String,
        point: String,
        conic: String,
        /// 1-based canonical tangent candidate slot; defaults to the first.
        #[arg(default_value_t = 1)]
        index: u32,
    },
    AddCommonTangent {
        label: String,
        first: String,
        second: String,
        /// 1-based canonical common tangent candidate slot; defaults to the first.
        #[arg(default_value_t = 1)]
        index: u32,
    },
    AddPoleFromLine {
        label: String,
        line: String,
        conic: String,
    },
    AddPolarFromPoint {
        label: String,
        point: String,
        conic: String,
    },
    AddPolarConic {
        label: String,
        reference: String,
        target: String,
        /// The mode names are polar lines and pole locus.
        mode: String,
    },
    AddTangentAtPoint {
        label: String,
        point: String,
        conic: String,
    },
    AddTangentPoint {
        label: String,
        tangent: String,
        conic: String,
    },
    AddCircularArc {
        label: String,
        center: String,
        start: String,
        end: String,
    },
    AddCircularSector {
        label: String,
        center: String,
        start: String,
        end: String,
    },
    AddSemicircle {
        label: String,
        start: String,
        end: String,
    },
    AddFilledPolygon {
        label: String,
        vertices: Vec<String>,
    },
    AddRegularPolygon {
        label: String,
        first: String,
        second: String,
        sides: u32,
    },
    AddPolygonArea {
        label: String,
        polygon: String,
    },
    TranslateFilledPolygon {
        label: String,
        dx: f64,
        dy: f64,
    },
    AddTranslatedPolygon {
        label: String,
        polygon: String,
        dx: f64,
        dy: f64,
    },
    AddReflectedLine {
        label: String,
        object: String,
        axis: String,
    },
    AddReflectedPoint {
        label: String,
        object: String,
        center: String,
    },
    AddTranslatedObject {
        label: String,
        object: String,
        from: String,
        to: String,
    },
    AddRotated {
        label: String,
        object: String,
        center: String,
        from: String,
        to: String,
    },
    AddDilated {
        label: String,
        object: String,
        center: String,
        from: String,
        to: String,
    },
    AddRotatedPairs {
        label: String,
        object: String,
        first: String,
        first_image: String,
        second: String,
        second_image: String,
    },
    AddMidpoint {
        label: String,
        first: String,
        second: String,
    },
    AddTriangleCenter {
        label: String,
        first: String,
        second: String,
        third: String,
        u: f64,
        v: f64,
        w: f64,
    },
    AddEtcCenter {
        label: String,
        id: u32,
        first: String,
        second: String,
        third: String,
        /// Select central, a, b, or c.
        #[arg(long, default_value = "central")]
        extraversion: String,
    },
    AddPerpendicularBisector {
        label: String,
        first: String,
        second: String,
    },
    AddAngleBisector {
        label: String,
        first: String,
        vertex: String,
        second: String,
    },
    AddLineAngleBisectors {
        first_label: String,
        second_label: String,
        first: String,
        second: String,
    },
    AddPointOnLocus {
        label: String,
        locus: String,
        parameter: f64,
    },
    MovePointOnLocus {
        label: String,
        parameter: f64,
    },
    /// Removes an object and all objects depending on it.
    Remove {
        label: String,
    },
    Undo,
    Redo,
}
