/// Failure while loading ETC data or evaluating a triangle-center expression.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EtcError {
    /// The external archive or one of its entries is malformed.
    #[error("invalid ETC archive: {0}")]
    Archive(String),
    /// No center has the requested ETC index.
    #[error("ETC center X({0}) does not exist")]
    UnknownCenter(u32),
    /// The index points at a shard entry the archive does not contain.
    #[error("ETC center X({id}) references missing shard {shard}")]
    MissingShard { id: u32, shard: u32 },
    /// A shard was decompressed but does not contain an indexed center.
    #[error("ETC shard {shard} does not contain X({id})")]
    CenterMissingFromShard { id: u32, shard: u32 },
    /// The reference triangle is not a finite, non-degenerate Euclidean triangle.
    #[error("invalid reference triangle: {0}")]
    InvalidTriangle(&'static str),
    /// An ETC expression is empty.
    #[error("ETC expression is empty")]
    EmptyExpression,
    /// A center expression does not have exactly three homogeneous components.
    #[error("ETC expression has {found} components, expected 3")]
    ComponentCount { found: usize },
    /// Only `x : :` is an unambiguous cyclic shorthand.
    #[error("ETC expression has incomplete or ambiguous coordinate components")]
    PartialCoordinates,
    /// A character outside the supported ETC vocabulary was found.
    #[error("unexpected character {ch:?} at byte {offset} in ETC expression")]
    UnexpectedCharacter { ch: char, offset: usize },
    /// A word contains a symbol outside the supported ETC vocabulary.
    #[error("unknown symbol {symbol:?} in ETC expression")]
    UnknownSymbol { symbol: String },
    /// The expression ended where an operand or closing delimiter was required.
    #[error("unexpected end of ETC expression")]
    UnexpectedEnd,
    /// A token was not the expected one.
    #[error("expected {expected} in ETC expression, found {found}")]
    Expected {
        expected: &'static str,
        found: String,
    },
    /// A numeric literal could not be parsed.
    #[error("invalid number {literal:?} in ETC expression")]
    InvalidNumber { literal: String },
    /// The expression nests deeper than the parser's safety limit.
    #[error("ETC expression exceeds the maximum nesting depth of {limit}")]
    NestingTooDeep { limit: usize },
    /// A division had a zero denominator.
    #[error("ETC expression divides by zero")]
    DivisionByZero,
    /// Evaluation produced infinity or NaN, for example `sqrt(-1)` or `0^-1`.
    #[error("ETC expression did not evaluate to a finite value")]
    NonFinite,
    /// The expression produced the invalid homogeneous weights `0 : 0 : 0`.
    #[error("ETC expression evaluated to zero weights")]
    ZeroWeights,
}
