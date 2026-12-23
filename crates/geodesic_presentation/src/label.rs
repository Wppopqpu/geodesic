//! Deterministic automatic label placement.
//!
//! This is the minimum-remaining-values strategy from `flandre.asy`: the most
//! constrained label chooses first, ties are broken by total conflict score and
//! then registration order, and the lowest-scoring direction wins.

/// Visual direction of a label around its anchor in a y-down coordinate system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelDirection {
    /// Right and up.
    NorthEast,
    /// Left and up.
    NorthWest,
    /// Right and down.
    SouthEast,
    /// Left and down.
    SouthWest,
    /// Centered horizontally, above the anchor.
    North,
    /// Centered vertically, right of the anchor.
    East,
    /// Centered horizontally, below the anchor.
    South,
    /// Centered vertically, left of the anchor.
    West,
}

impl LabelDirection {
    /// Candidate order: diagonals first, then cardinals.
    pub const ALL: [Self; 8] = [
        Self::NorthEast,
        Self::NorthWest,
        Self::SouthEast,
        Self::SouthWest,
        Self::North,
        Self::East,
        Self::South,
        Self::West,
    ];

    /// Top-left corner of the label box relative to the anchor.
    #[must_use]
    pub fn corner(self, size: (f64, f64), gap: f64) -> (f64, f64) {
        let (width, height) = size;
        let x = match self {
            Self::NorthEast | Self::SouthEast | Self::East => gap,
            Self::NorthWest | Self::SouthWest | Self::West => -gap - width,
            Self::North | Self::South => -width / 2.0,
        };
        let y = match self {
            Self::NorthEast | Self::NorthWest | Self::North => -gap - height,
            Self::SouthEast | Self::SouthWest | Self::South => gap,
            Self::East | Self::West => -height / 2.0,
        };
        (x, y)
    }
}

/// A label to place: anchor and ink size in one coordinate space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelCandidate {
    /// Anchor point, normally an object's screen position.
    pub anchor: (f64, f64),
    /// Ink-box size of the rendered text.
    pub size: (f64, f64),
}

#[derive(Clone, Copy)]
struct Box2 {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Box2 {
    fn overlaps(self, other: Self) -> bool {
        self.x <= other.x + other.width
            && other.x <= self.x + self.width
            && self.y <= other.y + other.height
            && other.y <= self.y + self.height
    }

    fn contains(self, point: (f64, f64)) -> bool {
        point.0 >= self.x
            && point.0 <= self.x + self.width
            && point.1 >= self.y
            && point.1 <= self.y + self.height
    }
}

fn box_for(candidate: LabelCandidate, direction: LabelDirection, gap: f64) -> Box2 {
    let (x, y) = direction.corner(candidate.size, gap);
    Box2 {
        x: candidate.anchor.0 + x,
        y: candidate.anchor.1 + y,
        width: candidate.size.0,
        height: candidate.size.1,
    }
}

fn same_point(first: (f64, f64), second: (f64, f64)) -> bool {
    (first.0 - second.0).abs() <= f64::EPSILON && (first.1 - second.1).abs() <= f64::EPSILON
}

fn score(
    index: usize,
    direction: LabelDirection,
    candidates: &[LabelCandidate],
    placed: &[Option<Box2>],
    obstacles: &[(f64, f64)],
    gap: f64,
) -> i32 {
    let candidate = candidates[index];
    let boxed = box_for(candidate, direction, gap);
    let mut score = 0;
    for obstacle in obstacles {
        if same_point(*obstacle, candidate.anchor) {
            continue;
        }
        if boxed.contains(*obstacle) {
            score += 100;
        }
    }
    for (other, placed) in placed.iter().enumerate() {
        if other == index {
            continue;
        }
        if let Some(placed) = placed
            && boxed.overlaps(*placed)
        {
            score += 1;
        }
    }
    score
}

/// Chooses a direction for every candidate.
///
/// Obstacles are point positions in the same space as the candidates. A
/// candidate's own anchor is not an obstacle against itself. Already placed
/// labels block later ones.
#[must_use]
pub fn place_labels(
    candidates: &[LabelCandidate],
    obstacles: &[(f64, f64)],
    gap: f64,
) -> Vec<LabelDirection> {
    let mut placed: Vec<Option<Box2>> = vec![None; candidates.len()];
    let mut directions: Vec<Option<LabelDirection>> = vec![None; candidates.len()];
    let mut remaining = candidates.len();
    while remaining > 0 {
        let Some(index) = most_constrained(&directions, candidates, &placed, obstacles, gap) else {
            break;
        };
        let best = lowest_score(index, candidates, &placed, obstacles, gap);
        directions[index] = Some(best);
        placed[index] = Some(box_for(candidates[index], best, gap));
        remaining -= 1;
    }
    directions
        .into_iter()
        .map(|direction| direction.unwrap_or(LabelDirection::NorthEast))
        .collect()
}

/// Picks the unplaced candidate with the fewest feasible directions, breaking
/// ties by the highest total conflict score and then registration order.
fn most_constrained(
    directions: &[Option<LabelDirection>],
    candidates: &[LabelCandidate],
    placed: &[Option<Box2>],
    obstacles: &[(f64, f64)],
    gap: f64,
) -> Option<usize> {
    let mut next = None;
    let mut lowest_feasible = usize::MAX;
    let mut highest_potential = i64::MIN;
    for (index, direction) in directions.iter().enumerate() {
        if direction.is_some() {
            continue;
        }
        let (feasible, potential) = direction_potential(index, candidates, placed, obstacles, gap);
        let better = next.is_none()
            || feasible < lowest_feasible
            || (feasible == lowest_feasible && potential > highest_potential);
        if better {
            next = Some(index);
            lowest_feasible = feasible;
            highest_potential = potential;
        }
    }
    next
}

/// Counts how many directions are conflict-free and sums their conflict scores.
fn direction_potential(
    index: usize,
    candidates: &[LabelCandidate],
    placed: &[Option<Box2>],
    obstacles: &[(f64, f64)],
    gap: f64,
) -> (usize, i64) {
    let mut feasible = 0;
    let mut potential = 0;
    for direction in LabelDirection::ALL {
        let score = score(index, direction, candidates, placed, obstacles, gap);
        if score == 0 {
            feasible += 1;
        }
        potential += i64::from(score);
    }
    (feasible, potential)
}

/// Chooses the direction with the least conflict for one candidate.
fn lowest_score(
    index: usize,
    candidates: &[LabelCandidate],
    placed: &[Option<Box2>],
    obstacles: &[(f64, f64)],
    gap: f64,
) -> LabelDirection {
    let mut best = LabelDirection::ALL[0];
    let mut best_score = i32::MAX;
    for direction in LabelDirection::ALL {
        let score = score(index, direction, candidates, placed, obstacles, gap);
        if score < best_score {
            best = direction;
            best_score = score;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::{LabelCandidate, LabelDirection, place_labels};

    fn candidate(x: f64, y: f64) -> LabelCandidate {
        LabelCandidate {
            anchor: (x, y),
            size: (10.0, 6.0),
        }
    }

    #[test]
    fn empty_input_places_nothing() {
        assert_eq!(place_labels(&[], &[], 2.0).len(), 0);
    }

    #[test]
    fn coincident_labels_take_different_directions() {
        let placed = place_labels(&[candidate(0.0, 0.0), candidate(0.0, 0.0)], &[], 2.0);
        assert_eq!(placed.len(), 2);
        assert_ne!(placed[0], placed[1]);
    }

    #[test]
    fn an_obstacle_pushes_the_label_to_another_direction() {
        let placed = place_labels(&[candidate(0.0, 0.0)], &[(8.0, -4.0)], 2.0);
        assert_ne!(placed[0], LabelDirection::NorthEast);
    }

    #[test]
    fn placement_is_deterministic() {
        let candidates = [
            candidate(0.0, 0.0),
            candidate(30.0, 0.0),
            candidate(0.0, 0.0),
        ];
        let obstacles = [(29.0, 0.0), (1.0, 1.0)];
        let first = place_labels(&candidates, &obstacles, 2.0);
        let second = place_labels(&candidates, &obstacles, 2.0);
        assert_eq!(first, second);
    }
}
