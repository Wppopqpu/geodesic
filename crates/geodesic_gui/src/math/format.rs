use crate::geodesic_core::{Label, ProjectiveLine, ProjectivePoint};

pub(super) fn call(name: &str, labels: &[&Label]) -> String {
    let arguments: Vec<_> = labels.iter().map(|label| label_latex(label)).collect();
    format!(
        r"= \mathrm{{{name}}}\left({}\right)",
        arguments.join(r",\ "),
    )
}

pub(super) fn call_many(name: &str, labels: &[Label]) -> String {
    let arguments: Vec<_> = labels.iter().map(label_latex).collect();
    format!(
        r"= \mathrm{{{name}}}\left({}\right)",
        arguments.join(r",\ "),
    )
}

/// Formats a label for math mode: single letters stay italic, longer ASCII
/// identifiers become upright text with escaped underscores.
pub(crate) fn label_latex(label: &Label) -> String {
    let text = label.as_str();
    let mut characters = text.chars();
    if let (Some(character), None) = (characters.next(), characters.next())
        && character.is_ascii_alphabetic()
    {
        return text.to_owned();
    }
    format!(r"\text{{{}}}", text.replace('_', r"\_"))
}

pub(super) fn point_latex(point: &ProjectivePoint) -> String {
    let [x, y, z] = point.coordinates();
    if z.im == 0.0 && z.re != 0.0 {
        let x = x / z;
        let y = y / z;
        return format!(
            r"\left({},\ {}\right)",
            complex(x.re, x.im),
            complex(y.re, y.im),
        );
    }
    format!(
        r"\left({} : {} : {}\right)",
        complex(x.re, x.im),
        complex(y.re, y.im),
        complex(z.re, z.im),
    )
}

pub(super) fn line_latex(line: &ProjectiveLine) -> String {
    let [a, b, c] = line.coefficients();
    format!(
        "{}x + {}y + {} = 0",
        complex(a.re, a.im),
        complex(b.re, b.im),
        complex(c.re, c.im),
    )
}

#[allow(
    clippy::float_cmp,
    reason = "Exact zero checks only normalize the displayed sign; no value is accumulated."
)]
pub(super) fn number(value: f64) -> String {
    let value = if value == 0.0 { 0.0 } else { value };
    format!("{value}")
}

#[allow(
    clippy::float_cmp,
    reason = "Exact zero and unit checks only choose a display form."
)]
fn complex(re: f64, im: f64) -> String {
    if im == 0.0 {
        return number(re);
    }
    let magnitude = if im.abs() == 1.0 {
        "i".to_owned()
    } else {
        format!("{}i", number(im.abs()))
    };
    if re == 0.0 {
        if im < 0.0 {
            format!("-{magnitude}")
        } else {
            magnitude
        }
    } else if im < 0.0 {
        format!("{} - {magnitude}", number(re))
    } else {
        format!("{} + {magnitude}", number(re))
    }
}
