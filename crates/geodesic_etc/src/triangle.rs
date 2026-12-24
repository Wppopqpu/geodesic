//! Reference triangle for evaluating ETC expressions.

use crate::EtcError;

/// Algebraic version of an ETC formula relative to the ordered vertices.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Extraversion {
    /// The ordinary triangle.
    #[default]
    Central,
    /// The A-extraversion.
    A,
    /// The B-extraversion.
    B,
    /// The C-extraversion.
    C,
}

impl Extraversion {
    /// Stable spelling used by project files and command adapters.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Central => "central",
            Self::A => "a",
            Self::B => "b",
            Self::C => "c",
        }
    }
}

impl std::str::FromStr for Extraversion {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "central" => Ok(Self::Central),
            "a" => Ok(Self::A),
            "b" => Ok(Self::B),
            "c" => Ok(Self::C),
            _ => Err("expected central, a, b, or c"),
        }
    }
}

/// Formula scalars, distinct from a valid Euclidean reference triangle.
#[derive(Clone, Copy)]
pub(crate) struct FormulaTriangle {
    sides: [f64; 3],
    angles: [f64; 3],
    area: f64,
    radius: f64,
    semiperimeter: f64,
    conway_omega: f64,
}

impl FormulaTriangle {
    pub(crate) fn new(triangle: &ReferenceTriangle, mode: Extraversion) -> Self {
        let mut sides = [triangle.a(), triangle.b(), triangle.c()];
        let mut angles = [triangle.angle_a(), triangle.angle_b(), triangle.angle_c()];
        let index = match mode {
            Extraversion::Central => None,
            Extraversion::A => Some(0),
            Extraversion::B => Some(1),
            Extraversion::C => Some(2),
        };
        if let Some(index) = index {
            sides[index] = -sides[index];
            for (i, angle) in angles.iter_mut().enumerate() {
                *angle = if i == index {
                    -*angle
                } else {
                    std::f64::consts::PI - *angle
                };
            }
        }
        Self {
            sides,
            angles,
            area: if index.is_some() {
                -triangle.area()
            } else {
                triangle.area()
            },
            radius: triangle.circumradius(),
            semiperimeter: sides.iter().sum::<f64>() / 2.0,
            conway_omega: triangle.conway_omega(),
        }
    }

    pub(crate) fn cyclic(mut self) -> Self {
        self.sides.rotate_left(1);
        self.angles.rotate_left(1);
        self
    }

    pub(crate) fn a(&self) -> f64 {
        self.sides[0]
    }
    pub(crate) fn b(&self) -> f64 {
        self.sides[1]
    }
    pub(crate) fn c(&self) -> f64 {
        self.sides[2]
    }
    pub(crate) fn angle_a(&self) -> f64 {
        self.angles[0]
    }
    pub(crate) fn angle_b(&self) -> f64 {
        self.angles[1]
    }
    pub(crate) fn angle_c(&self) -> f64 {
        self.angles[2]
    }
    pub(crate) fn area(&self) -> f64 {
        self.area
    }
    pub(crate) fn circumradius(&self) -> f64 {
        self.radius
    }
    pub(crate) fn semiperimeter(&self) -> f64 {
        self.semiperimeter
    }
    pub(crate) fn inradius(&self) -> f64 {
        self.area / self.semiperimeter()
    }
    pub(crate) fn conway_a(&self) -> f64 {
        (self.b().powi(2) + self.c().powi(2) - self.a().powi(2)) / 2.0
    }
    pub(crate) fn conway_b(&self) -> f64 {
        self.cyclic().conway_a()
    }
    pub(crate) fn conway_c(&self) -> f64 {
        self.cyclic().cyclic().conway_a()
    }
    pub(crate) fn conway_omega(&self) -> f64 {
        self.conway_omega
    }
    pub(crate) fn brocard_angle(&self) -> f64 {
        (2.0 * self.area / self.conway_omega()).atan()
    }
}

/// A Euclidean reference triangle described by its side lengths.
///
/// Sides `a`, `b`, and `c` are opposite vertices `A`, `B`, and `C`
/// respectively. Angles, area, radii, and Conway notation are derived on
/// demand from the sides, so a triangle only stores its three side lengths.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReferenceTriangle {
    a: f64,
    b: f64,
    c: f64,
}

impl ReferenceTriangle {
    /// Creates a reference triangle from side lengths.
    ///
    /// # Errors
    /// Returns [`EtcError::InvalidTriangle`] unless the sides are finite,
    /// positive, and satisfy the strict triangle inequality with a positive
    /// finite area.
    pub fn new(a: f64, b: f64, c: f64) -> Result<Self, EtcError> {
        if !a.is_finite() || !b.is_finite() || !c.is_finite() {
            return Err(EtcError::InvalidTriangle("side lengths must be finite"));
        }
        if a <= 0.0 || b <= 0.0 || c <= 0.0 {
            return Err(EtcError::InvalidTriangle("side lengths must be positive"));
        }
        if a + b <= c || b + c <= a || c + a <= b {
            return Err(EtcError::InvalidTriangle(
                "side lengths must satisfy the strict triangle inequality",
            ));
        }
        if !(a * b).is_finite() || !(b * c).is_finite() || !(c * a).is_finite() {
            return Err(EtcError::InvalidTriangle("side lengths are too large"));
        }
        let triangle = Self { a, b, c };
        let area = triangle.area();
        if !area.is_finite() || area <= 0.0 {
            return Err(EtcError::InvalidTriangle(
                "side lengths describe a degenerate triangle",
            ));
        }
        Ok(triangle)
    }

    /// Side `a`, opposite vertex `A`.
    #[must_use]
    pub fn a(&self) -> f64 {
        self.a
    }

    /// Side `b`, opposite vertex `B`.
    #[must_use]
    pub fn b(&self) -> f64 {
        self.b
    }

    /// Side `c`, opposite vertex `C`.
    #[must_use]
    pub fn c(&self) -> f64 {
        self.c
    }

    /// Angle `A` in radians.
    #[must_use]
    pub fn angle_a(&self) -> f64 {
        ((self.b * self.b + self.c * self.c - self.a * self.a) / (2.0 * self.b * self.c))
            .clamp(-1.0, 1.0)
            .acos()
    }

    /// Angle `B` in radians.
    #[must_use]
    pub fn angle_b(&self) -> f64 {
        ((self.c * self.c + self.a * self.a - self.b * self.b) / (2.0 * self.c * self.a))
            .clamp(-1.0, 1.0)
            .acos()
    }

    /// Angle `C` in radians.
    #[must_use]
    pub fn angle_c(&self) -> f64 {
        ((self.a * self.a + self.b * self.b - self.c * self.c) / (2.0 * self.a * self.b))
            .clamp(-1.0, 1.0)
            .acos()
    }

    /// Semiperimeter `s = (a + b + c) / 2`.
    #[must_use]
    pub fn semiperimeter(&self) -> f64 {
        (self.a + self.b + self.c) / 2.0
    }

    /// Area `S` by Heron's formula.
    #[must_use]
    pub fn area(&self) -> f64 {
        let s = self.semiperimeter();
        (s * (s - self.a) * (s - self.b) * (s - self.c))
            .max(0.0)
            .sqrt()
    }

    /// Circumradius `R = abc / (4S)`.
    #[must_use]
    pub fn circumradius(&self) -> f64 {
        self.a * self.b * self.c / (4.0 * self.area())
    }

    /// Inradius `r = S / s`.
    #[must_use]
    pub fn inradius(&self) -> f64 {
        self.area() / self.semiperimeter()
    }

    /// Conway notation `SA = (b² + c² - a²) / 2`.
    #[must_use]
    pub fn conway_a(&self) -> f64 {
        (self.b * self.b + self.c * self.c - self.a * self.a) / 2.0
    }

    /// Conway notation `SB = (c² + a² - b²) / 2`.
    #[must_use]
    pub fn conway_b(&self) -> f64 {
        (self.c * self.c + self.a * self.a - self.b * self.b) / 2.0
    }

    /// Conway notation `SC = (a² + b² - c²) / 2`.
    #[must_use]
    pub fn conway_c(&self) -> f64 {
        (self.a * self.a + self.b * self.b - self.c * self.c) / 2.0
    }

    /// Conway notation `SW = SA + SB + SC = (a² + b² + c²) / 2`.
    #[must_use]
    pub fn conway_omega(&self) -> f64 {
        (self.a * self.a + self.b * self.b + self.c * self.c) / 2.0
    }

    /// Brocard angle `omega` in radians.
    #[must_use]
    pub fn brocard_angle(&self) -> f64 {
        (4.0 * self.area() / (self.a * self.a + self.b * self.b + self.c * self.c)).atan()
    }
}

#[cfg(test)]
mod tests {
    use super::ReferenceTriangle;
    use crate::EtcError;

    #[test]
    fn derives_classical_values() {
        let triangle = ReferenceTriangle::new(3.0, 4.0, 5.0).expect("3-4-5 triangle");
        assert!((triangle.area() - 6.0).abs() < 1e-12);
        assert!((triangle.semiperimeter() - 6.0).abs() < 1e-12);
        assert!((triangle.circumradius() - 2.5).abs() < 1e-12);
        assert!((triangle.inradius() - 1.0).abs() < 1e-12);
        assert!((triangle.angle_c() - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    }

    #[test]
    fn conway_notation_sums_to_sw() {
        let triangle = ReferenceTriangle::new(4.0, 5.0, 6.0).expect("triangle");
        let sum = triangle.conway_a() + triangle.conway_b() + triangle.conway_c();
        assert!((sum - triangle.conway_omega()).abs() < 1e-12);
    }

    #[test]
    fn rejects_degenerate_and_invalid_sides() {
        for (a, b, c) in [
            (1.0, 2.0, 3.0),
            (-1.0, 2.0, 2.0),
            (f64::NAN, 2.0, 2.0),
            (f64::INFINITY, 2.0, 2.0),
        ] {
            assert!(matches!(
                ReferenceTriangle::new(a, b, c),
                Err(EtcError::InvalidTriangle(_))
            ));
        }
    }
}
