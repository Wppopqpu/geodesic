use std::fmt::Write;

use geodesic_core::Label;
use geodesic_document::{
    LinePattern, ObjectStyle, PointShape, ProjectError, StyleBinding, StyleCategory,
};

use super::values::{number, string, symbol};

pub(super) fn parse_style(form: &[lexpr::Value]) -> Result<ObjectStyle, ProjectError> {
    let color = parse_style_color(form)?;
    let mut style = parse_style_sizes(form, color)?;
    if form.len() >= 7 {
        let shape = form.len() - 2;
        let pattern = form.len() - 1;
        style.point_shape = parse_point_shape(symbol(&form[shape])?)?;
        style.line_pattern = parse_line_pattern(symbol(&form[pattern])?)?;
    }
    Ok(style)
}

fn parse_style_color(form: &[lexpr::Value]) -> Result<String, ProjectError> {
    let color = string(&form[2])?.to_owned();
    if !color.starts_with('#')
        || color.len() != 7
        || !color[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(ProjectError::Invalid(
            "style color must be a #RRGGBB value".to_owned(),
        ));
    }
    Ok(color)
}

fn parse_style_sizes(form: &[lexpr::Value], color: String) -> Result<ObjectStyle, ProjectError> {
    if matches!(form.len(), 6 | 8) {
        let point_diameter = number(form, 3)?;
        let line_width = number(form, 4)?;
        let opacity = number(form, 5)?;
        if !(point_diameter.is_sign_positive()
            && line_width.is_sign_positive()
            && (0.0..=1.0).contains(&opacity))
        {
            return Err(ProjectError::Invalid(
                "style lengths must be positive and opacity must be within 0..=1".to_owned(),
            ));
        }
        return Ok(ObjectStyle {
            color,
            point_diameter,
            line_width,
            opacity,
            ..ObjectStyle::default()
        });
    }
    // Versions 1 and 2 used one size for both the point radius and half
    // the line width in canvas units (`0.03` units per logical pixel).
    let size = number(form, 3)?;
    let opacity = number(form, 4)?;
    if !(size.is_sign_positive() && (0.0..=1.0).contains(&opacity)) {
        return Err(ProjectError::Invalid(
            "style size must be positive and opacity must be within 0..=1".to_owned(),
        ));
    }
    Ok(ObjectStyle {
        color,
        point_diameter: size * 50.0,
        line_width: size * 12.5,
        opacity,
        ..ObjectStyle::default()
    })
}

fn parse_point_shape(name: &str) -> Result<PointShape, ProjectError> {
    match name {
        "circle" => Ok(PointShape::Circle),
        "square" => Ok(PointShape::Square),
        "diamond" => Ok(PointShape::Diamond),
        "triangle" => Ok(PointShape::Triangle),
        other => Err(ProjectError::Invalid(format!(
            "unknown point shape `{other}`",
        ))),
    }
}

fn point_shape_name(shape: PointShape) -> &'static str {
    match shape {
        PointShape::Circle => "circle",
        PointShape::Square => "square",
        PointShape::Diamond => "diamond",
        PointShape::Triangle => "triangle",
    }
}

fn parse_line_pattern(name: &str) -> Result<LinePattern, ProjectError> {
    match name {
        "solid" => Ok(LinePattern::Solid),
        "dashed" => Ok(LinePattern::Dashed),
        "dotted" => Ok(LinePattern::Dotted),
        other => Err(ProjectError::Invalid(format!(
            "unknown line pattern `{other}`",
        ))),
    }
}

fn line_pattern_name(pattern: LinePattern) -> &'static str {
    match pattern {
        LinePattern::Solid => "solid",
        LinePattern::Dashed => "dashed",
        LinePattern::Dotted => "dotted",
    }
}

pub(super) fn parse_style_category(name: &str) -> Result<StyleCategory, ProjectError> {
    match name {
        "point" => Ok(StyleCategory::Point),
        "line" => Ok(StyleCategory::Line),
        "conic" => Ok(StyleCategory::Conic),
        "polygon" => Ok(StyleCategory::Polygon),
        other => Err(ProjectError::Invalid(format!(
            "unknown style category `{other}`",
        ))),
    }
}

pub(super) fn write_style_binding(
    output: &mut String,
    form: &str,
    label: &Label,
    binding: &StyleBinding,
) {
    match binding {
        StyleBinding::Concrete(style) => {
            let point_shape = point_shape_name(style.point_shape);
            let line_pattern = line_pattern_name(style.line_pattern);
            let _ = write!(
                output,
                r#" ({form} {label} "{}" {} {} {} {point_shape} {line_pattern})"#,
                style.color, style.point_diameter, style.line_width, style.opacity,
            );
        }
        StyleBinding::Fallback(target) => {
            let form = if form == "style" {
                "style_use"
            } else {
                "style_preset_use"
            };
            let _ = write!(output, " ({form} {label} {target})");
        }
    }
}

pub(super) fn style_category_name(category: StyleCategory) -> &'static str {
    match category {
        StyleCategory::Point => "point",
        StyleCategory::Line => "line",
        StyleCategory::Conic => "conic",
        StyleCategory::Polygon => "polygon",
    }
}
