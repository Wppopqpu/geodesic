use crate::Label;

/// Failure while parsing a public object label.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LabelError {
    /// Labels cannot be empty.
    #[error("label must not be empty")]
    Empty,
    /// Labels use a portable ASCII identifier grammar in scripts and CLI input.
    #[error(
        "label `{value}` must start each `::`-separated segment with an ASCII letter and use only ASCII letters, digits, or underscores"
    )]
    Invalid { value: String },
}

/// Failure while creating or evaluating a projective value.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum ProjectiveError {
    /// Homogeneous components must be finite.
    #[error("homogeneous coordinates must be finite")]
    NonFiniteCoordinates,
    /// Homogeneous coordinates must contain a non-zero component.
    #[error("homogeneous coordinates must not all be zero")]
    ZeroCoordinates,
    /// Two lines do not have a unique intersection point.
    #[error("lines do not have a unique projective intersection")]
    NonUniqueIntersection,
    /// A straight object has no unique point at infinity, such as the line at
    /// infinity.
    #[error("straight object has no unique point at infinity")]
    UndefinedInfinityPoint,
    /// An affine construction needs a real finite point.
    #[error("construction requires a real finite affine point")]
    NonRealAffinePoint,
    /// A line construction needs a real affine supporting line.
    #[error("construction requires a real affine line")]
    NonRealAffineLine,
    /// A bounded or directional construction needs two distinct points.
    #[error("construction requires distinct affine points")]
    CoincidentAffinePoints,
    /// An angle bisector is undefined for a straight or zero angle.
    #[error("construction requires a non-straight affine angle")]
    DegenerateAffineAngle,
    /// Supporting lines meet outside a bounded locus.
    #[error("intersection lies outside a bounded locus")]
    IntersectionOutsideLocus,
    /// The two loci share no point.
    #[error("objects do not intersect")]
    NoIntersection,
    /// The intersection has fewer points than the requested branch.
    #[error("intersection does not have the requested branch")]
    IntersectionBranchMissing,
    /// Legacy error retained for callers compiled against strict exclusions.
    ///
    /// Remaining-intersection evaluation now consumes the nearest occurrence
    /// instead of producing this error for an off-locus finite point.
    #[error("excluded point is not an intersection of the supplied loci")]
    ExcludedPointNotIntersection,
    /// Conic intersection is not supported for the supplied conics.
    #[error("unsupported conic intersection")]
    UnsupportedConicIntersection,
    /// The conic coefficients or computed roots are too uncertain to use.
    #[error("conic intersection is numerically unreliable")]
    UnreliableConicIntersection,
    /// A circle needs a finite affine center, even when it is complex.
    #[error("circle construction requires a finite affine center")]
    NonFiniteConicCenter,
    /// The supplied points do not determine a non-degenerate circle.
    #[error("circle construction requires non-degenerate input points")]
    DegenerateConic,
    /// A circular arc or sector needs points at the same positive radius.
    #[error("circular construction requires distinct points on one real circle")]
    InvalidCircularArc,
    /// A bounded or directional locus only accepts a real parameter.
    #[error("bounded or directional locus requires a real parameter")]
    NonRealLocusParameter,
    /// The conic has no parameterization in the current circle-only slice.
    #[error("conic parameterization requires a circle")]
    UnsupportedConicParameterization,
    /// A line is not tangent to the supplied non-degenerate conic.
    #[error("line is not tangent to the conic")]
    NotTangentLine,
    /// An affine construction needs a finite point, not a point at infinity.
    #[error("construction requires a finite affine point")]
    InfiniteAffinePoint,
    /// A transformation matrix is not invertible.
    #[error("transformation matrix is not invertible")]
    DegenerateTransform,
}

/// Failure while applying a command to a construction.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CommandError {
    /// The ETC id or its formula cannot be loaded or parsed.
    #[error("invalid ETC center X({id}): {reason}")]
    InvalidEtcCenter { id: u32, reason: String },
    /// A label is already bound in the construction.
    #[error("object label `{label}` already exists")]
    DuplicateLabel { label: Label },
    /// A label is reserved for a built-in object and cannot be created,
    /// moved, or removed.
    #[error("object label `{label}` is reserved for a built-in object")]
    ReservedLabel { label: Label },
    /// A command references no existing object.
    #[error("object label `{label}` does not exist")]
    UnknownLabel { label: Label },
    /// A command needs an object of a different kind.
    #[error("object `{label}` is not a {expected}")]
    WrongObjectKind {
        label: Label,
        expected: &'static str,
    },
    /// A bounded real-affine construction references a non-renderable point.
    #[error("object `{label}` must be a real finite point for this construction")]
    NotRealAffinePoint { label: Label },
    /// A supplied scalar parameter is outside the construction's domain.
    #[error("object `{label}` requires a finite positive radius")]
    InvalidRadius { label: Label },
    /// A polygon requires at least three vertex references.
    #[error("polygon `{label}` requires at least three vertices")]
    TooFewPolygonVertices { label: Label },
    /// A regular polygon's side count must be within the supported bound.
    #[error("regular polygon `{label}` requires between 3 and 10000 sides")]
    InvalidPolygonSides { label: Label },
    /// A regular polygon vertex index is outside the polygon.
    #[error("regular polygon `{polygon}` has no vertex {index}")]
    InvalidPolygonVertex { polygon: Label, index: u32 },
    /// A translation requires finite displacement components.
    #[error("object `{label}` requires a finite translation")]
    InvalidTranslation { label: Label },
    /// A polygon cannot be translated by moving its defining vertices.
    #[error(
        "polygon `{label}` requires distinct free real-affine vertices and a finite translation"
    )]
    PolygonNotMovable { label: Label },
    /// An intersection branch is zero or beyond the pair's maximum.
    #[error("intersection `{label}` requires a branch between 1 and {maximum}")]
    InvalidIntersectionBranch {
        label: Label,
        branch: u32,
        maximum: u32,
    },
    /// A multi-point intersection command received the wrong number of labels.
    #[error("intersection accepts between 1 and {expected} labels, received {count}")]
    InvalidIntersectionLabels { count: usize, expected: u32 },
    /// A remaining-intersection index is zero or beyond the pair's maximum.
    #[error("intersection `{label}` requires a remaining index between 1 and {maximum}")]
    InvalidRemainingIndex {
        label: Label,
        index: u32,
        maximum: u32,
    },
    /// Persisted intersection state is inconsistent with the construction.
    #[error("invalid intersection state: {reason}")]
    InvalidIntersectionState { reason: String },
    /// Persisted common-tangent state is inconsistent with the construction.
    #[error("invalid common tangent state: {reason}")]
    InvalidCommonTangentState { reason: String },
    /// Persisted point/conic tangent state is inconsistent with the construction.
    #[error("invalid point tangent state: {reason}")]
    InvalidPointTangentState { reason: String },
    /// A tangent candidate index is zero or beyond the pair's maximum.
    #[error("tangent `{label}` requires a candidate index between 1 and {maximum}")]
    InvalidTangentIndex {
        label: Label,
        index: u32,
        maximum: u32,
    },
    /// A remaining tangent candidate index is zero or beyond the pair's
    /// maximum.
    #[error("remaining tangent `{label}` requires an index between 1 and {maximum}")]
    InvalidRemainingTangentIndex {
        label: Label,
        index: u32,
        maximum: u32,
    },
    /// A tangent-at-point command references a point outside its conic.
    #[error("point `{point}` is not incident with conic `{conic}`")]
    PointNotOnConic { point: Label, conic: Label },
}

/// Failure while evaluating a construction definition.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum EvaluationError {
    /// The ETC formula is undefined for the current triangle.
    #[error("cannot evaluate ETC center `{label}` X({id}): {reason}")]
    EtcCenter {
        label: Label,
        id: u32,
        reason: String,
    },
    /// An object definition references no existing object.
    #[error("object `{label}` depends on missing object `{dependency}")]
    MissingDependency { label: Label, dependency: Label },
    /// An object definition expects a point or line but received another kind.
    #[error("object `{label}` depends on `{dependency}`, which is not a {expected}")]
    WrongDependencyKind {
        label: Label,
        dependency: Label,
        expected: &'static str,
    },
    /// The projective operation itself is undefined.
    #[error("cannot evaluate `{label}`: {source}")]
    Projective {
        label: Label,
        #[source]
        source: ProjectiveError,
    },
    /// An otherwise valid definition depends on an object currently undefined
    /// due to a recoverable geometric degeneracy.
    #[error("cannot evaluate `{label}` while dependency `{dependency}` is undefined")]
    UndefinedDependency { label: Label, dependency: Label },
    /// Polygon geometry is temporarily invalid.
    #[error("cannot evaluate polygon `{label}`: {source}")]
    Polygon {
        label: Label,
        #[source]
        source: crate::PolygonError,
    },
    /// A derived polygon vertex is outside the evaluated polygon.
    #[error("cannot evaluate `{label}`: polygon `{polygon}` has no vertex {index}")]
    MissingPolygonVertex {
        label: Label,
        polygon: Label,
        index: u32,
    },
}

/// Failure while evaluating a command preview without committing it.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum PreviewError {
    /// The previewed command is invalid for the current construction.
    #[error(transparent)]
    Command(#[from] CommandError),
    /// The previewed construction cannot be evaluated.
    #[error(transparent)]
    Evaluation(#[from] EvaluationError),
}

/// Failure while navigating construction command history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HistoryError {
    /// No earlier construction state exists.
    #[error("there is no construction change to undo")]
    NothingToUndo,
    /// No later construction state exists.
    #[error("there is no construction change to redo")]
    NothingToRedo,
}
