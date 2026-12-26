use std::collections::BTreeMap;

use crate::{
    EvaluationError, Label, ProjectiveError, ProjectiveLine, ProjectivePoint, RealAffinePoint,
    TangentCandidate,
};

pub(super) type IntersectionSolutions = Vec<Option<ProjectivePoint>>;
pub(super) type IntersectionCache =
    BTreeMap<(Label, Label), Result<IntersectionSolutions, ProjectiveError>>;
type PointTangentCache =
    BTreeMap<(Label, Label), Result<Vec<(ProjectiveLine, usize)>, ProjectiveError>>;
type CommonTangentCache = BTreeMap<(Label, Label), Result<Vec<TangentCandidate>, ProjectiveError>>;

/// Intermediate evaluation results shared by one immutable evaluation pass.
///
/// This is computation-only state: it is unrelated to GUI object selection
/// buffers and does not assign persistent branch identities. Tangent candidate
/// entries contain independently ordered raw candidates; continuity matching
/// and point/common-tangent ordering remain separate layers.
#[derive(Default)]
pub(super) struct ComputationCache {
    pub(super) polygon_vertices: BTreeMap<Label, Result<Vec<RealAffinePoint>, EvaluationError>>,
    pub(super) intersections: IntersectionCache,
    pub(super) point_tangent_candidates: PointTangentCache,
    pub(super) common_tangent_candidates: CommonTangentCache,
}
