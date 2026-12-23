use crate::LabelError;
use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

/// A unique, public case-preserving ASCII geometric-object identity.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Label(String);

/// Compares labels in natural order: digit runs compare numerically and all
/// other runs compare lexicographically.
///
/// This is a display order, not the canonical [`Ord`] identity order used by
/// `BTreeMap` keys.
#[must_use]
pub fn natural_label_cmp(left: &Label, right: &Label) -> Ordering {
    natural_cmp(left.as_str(), right.as_str())
}

fn natural_cmp(mut left: &str, mut right: &str) -> Ordering {
    loop {
        match (left.is_empty(), right.is_empty()) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            (false, false) => {}
        }
        let left_digits = left.as_bytes()[0].is_ascii_digit();
        let right_digits = right.as_bytes()[0].is_ascii_digit();
        match (left_digits, right_digits) {
            (true, true) => {
                let (left_run, left_rest) = split_run(left, true);
                let (right_run, right_rest) = split_run(right, true);
                let ordering = compare_digit_runs(left_run, right_run);
                if ordering != Ordering::Equal {
                    return ordering;
                }
                left = left_rest;
                right = right_rest;
            }
            (false, false) => {
                let (left_run, left_rest) = split_run(left, false);
                let (right_run, right_rest) = split_run(right, false);
                let ordering = left_run.cmp(right_run);
                if ordering != Ordering::Equal {
                    return ordering;
                }
                left = left_rest;
                right = right_rest;
            }
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
        }
    }
}

fn split_run(value: &str, digits: bool) -> (&str, &str) {
    let end = value
        .bytes()
        .position(|byte| byte.is_ascii_digit() != digits)
        .unwrap_or(value.len());
    value.split_at(end)
}

fn compare_digit_runs(left: &str, right: &str) -> Ordering {
    let left_digits = left.trim_start_matches('0');
    let right_digits = right.trim_start_matches('0');
    left_digits
        .len()
        .cmp(&right_digits.len())
        .then_with(|| left_digits.cmp(right_digits))
        .then_with(|| left.len().cmp(&right.len()))
        .then_with(|| left.cmp(right))
}

impl Label {
    /// Parses a label accepted by scripts, CLI requests, and project files.
    ///
    /// # Errors
    ///
    /// Returns [`LabelError`] when `value` is empty or not a portable ASCII
    /// identifier. Labels preserve their case and compare case-sensitively.
    /// Each `::`-separated segment starts with a letter and continues with
    /// letters, digits, or underscores.
    pub fn parse(value: impl Into<String>) -> Result<Self, LabelError> {
        let value = value.into();
        if value.is_empty() {
            return Err(LabelError::Empty);
        }

        let valid = value.split("::").all(|segment| {
            !segment.is_empty()
                && segment.bytes().enumerate().all(|(index, byte)| match byte {
                    b'a'..=b'z' | b'A'..=b'Z' => true,
                    b'0'..=b'9' | b'_' => index > 0,
                    _ => false,
                })
                && !segment.ends_with('_')
                && !segment.contains("__")
        });

        if valid {
            Ok(Self(value))
        } else {
            Err(LabelError::Invalid { value })
        }
    }

    /// Returns the canonical label text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Label {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for Label {
    type Err = LabelError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

#[cfg(test)]
mod tests {
    use super::{Label, natural_cmp, natural_label_cmp};
    use std::cmp::Ordering;

    #[test]
    fn natural_order_compares_digit_runs_numerically() {
        let two = Label::parse("intersection_2").expect("label");
        let ten = Label::parse("intersection_10").expect("label");
        assert_eq!(natural_label_cmp(&two, &ten), Ordering::Less);
        assert_eq!(natural_cmp("point_1", "point_2"), Ordering::Less);
        assert_eq!(natural_cmp("point_2", "point_10"), Ordering::Less);
        assert_eq!(natural_cmp("point_10", "point_2"), Ordering::Greater);
    }

    #[test]
    fn natural_order_is_case_sensitive_and_handles_separators() {
        assert_eq!(natural_cmp("Point_2", "point_2"), Ordering::Less);
        assert_eq!(natural_cmp("a::b_2", "a::b_10"), Ordering::Less);
        assert_eq!(natural_cmp("a_b_2", "a_b_10"), Ordering::Less);
        assert_eq!(natural_cmp("a::b", "a_b"), Ordering::Less);
        assert_eq!(natural_cmp("A", "a"), Ordering::Less);
        assert_eq!(natural_cmp("same", "same"), Ordering::Equal);
    }

    #[test]
    fn accepts_case_preserving_ascii_labels() {
        for value in [
            "a",
            "A",
            "point_a",
            "PointA",
            "line2",
            "point_2",
            "builtin::I",
            "a::b_c",
        ] {
            assert!(
                Label::parse(value).is_ok(),
                "expected {value:?} to be valid",
            );
        }
    }

    #[test]
    fn rejects_non_identifier_labels() {
        for value in [
            "", "point-a", "2point", "point_", "point__a", "点", "::a", "a::", "a:::b", "a:b",
            "a::2b", "a::b_",
        ] {
            assert!(
                Label::parse(value).is_err(),
                "expected {value:?} to be invalid",
            );
        }
    }

    #[test]
    fn treats_case_as_part_of_the_public_identity() {
        assert_ne!(
            Label::parse("A").expect("label"),
            Label::parse("a").expect("label"),
        );
    }
}
