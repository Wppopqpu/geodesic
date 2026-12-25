//! View geometry shared by the canvas and the SVG exporter.
//!
//! Everything here is expressed in world units or logical pixels; it has no
//! dependency on the document model or on any renderer.

/// Caption font size in PostScript points, shared by the canvas and SVG export.
pub const CAPTION_FONT_SIZE_PT: i64 = 16;

/// Caption font size as a canvas-native floating-point value.
pub const CAPTION_FONT_SIZE_PT_F32: f32 = 16.0;

/// Logical pixels per PostScript point at the conventional 96 dpi.
///
/// Styles persist physical lengths in points; both renderers convert them to
/// logical pixels before applying their own pixel scale.
pub const LOGICAL_PIXELS_PER_BP: f32 = 4.0 / 3.0;

/// Normal 1x camera scale shared by the default view and SVG export.
pub const NORMAL_WORLD_PER_PIXEL: f64 = 0.02;

/// The viewport an SVG export mirrors.
///
/// The default matches the application's default camera: a 20 by 20
/// world-unit view centered at the origin with 0.02 world units per logical
/// pixel. Lengths that are constant on screen (line widths, point radii,
/// dashes, caption text) are converted through [`Self::world_per_pixel`].
#[derive(Clone, Debug, PartialEq)]
pub struct ViewSpec {
    /// World x of the viewport center.
    pub center_x: f64,
    /// World y of the viewport center.
    pub center_y: f64,
    /// Half the viewport width in world units.
    pub half_width: f64,
    /// Half the viewport height in world units.
    pub half_height: f64,
    /// World units per logical screen pixel.
    pub world_per_pixel: f64,
    /// Canvas chrome to mirror, or `None` for geometry only.
    pub chrome: Option<CanvasChrome>,
}

impl Default for ViewSpec {
    fn default() -> Self {
        Self {
            center_x: 0.0,
            center_y: 0.0,
            half_width: 10.0,
            half_height: 10.0,
            world_per_pixel: NORMAL_WORLD_PER_PIXEL,
            chrome: None,
        }
    }
}

impl ViewSpec {
    /// Visible world bounds as `(left, right, bottom, top)`.
    #[must_use]
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        (
            self.center_x - self.half_width,
            self.center_x + self.half_width,
            self.center_y - self.half_height,
            self.center_y + self.half_height,
        )
    }

    /// Returns this view expanded by `pixels` logical pixels on every side.
    ///
    /// The pixel scale, center, and chrome are preserved, so the gap keeps a
    /// constant printed size.
    #[must_use]
    pub fn padded(&self, pixels: f64) -> Self {
        let margin = pixels.max(0.0) * self.world_per_pixel;
        Self {
            half_width: self.half_width + margin,
            half_height: self.half_height + margin,
            ..self.clone()
        }
    }

    /// Converts logical screen pixels to world units.
    #[must_use]
    pub fn pixels_to_world(&self, pixels: f64) -> f64 {
        pixels * self.world_per_pixel
    }

    /// Converts PostScript points to world units at the canvas pixel scale.
    #[must_use]
    pub fn points_to_world(&self, points: f64) -> f64 {
        points * f64::from(LOGICAL_PIXELS_PER_BP) * self.world_per_pixel
    }
}

/// Clips a segment to an axis-aligned viewport with Liang-Barsky.///
/// `bounds` is `(left, right, bottom, top)` in the same coordinate system as
/// the endpoints. Returns the visible endpoint pair, or `None` when the
/// segment lies entirely outside.
#[must_use]
pub fn clip_segment(
    start: (f64, f64),
    end: (f64, f64),
    bounds: (f64, f64, f64, f64),
) -> Option<((f64, f64), (f64, f64))> {
    let (left, right, bottom, top) = bounds;
    let (dx, dy) = (end.0 - start.0, end.1 - start.1);
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    for (direction, distance) in [
        (-dx, start.0 - left),
        (dx, right - start.0),
        (-dy, start.1 - bottom),
        (dy, top - start.1),
    ] {
        if direction == 0.0 {
            if distance < 0.0 {
                return None;
            }
            continue;
        }
        let ratio = distance / direction;
        if direction < 0.0 {
            if ratio > high {
                return None;
            }
            low = f64::max(low, ratio);
        } else {
            if ratio < low {
                return None;
            }
            high = f64::min(high, ratio);
        }
    }
    let at = |parameter: f64| (start.0 + parameter * dx, start.1 + parameter * dy);
    Some((at(low), at(high)))
}

/// On-screen canvas chrome mirrored by an SVG export.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasChrome {
    /// Canvas background as `#RRGGBB`.
    pub background: String,
    /// Grid line color as `#RRGGBB`.
    pub grid: String,
    /// Axis line color as `#RRGGBB`.
    pub axes: String,
    /// Color for captions and axis tick labels as `#RRGGBB`.
    pub text_color: String,
    /// Whether the background grid is shown.
    pub show_grid: bool,
    /// Whether the coordinate axes and their tick labels are shown.
    pub show_axes: bool,
}

/// World-unit grid spacing for a canvas scale, targeting about 50 pixels.
#[must_use]
pub fn grid_step(scale: f32) -> f32 {
    nice_step((50.0 * scale).max(f32::MIN_POSITIVE))
}

/// Rounds a minimum spacing up to 1, 2, or 5 times a power of ten.
#[must_use]
pub fn nice_step(minimum: f32) -> f32 {
    let exponent = minimum.log10().floor();
    let magnitude = 10.0_f32.powf(exponent);
    let normalized = minimum / magnitude;
    let multiplier = if normalized <= 1.0 {
        1.0
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 5.0 {
        5.0
    } else {
        10.0
    };
    multiplier * magnitude
}

/// A pixel rectangle for axis-label placement, with the origin at the
/// viewport's top-left and y pointing down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelArea {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

/// One axis tick label with its top-left pixel position.
#[derive(Clone, Debug, PartialEq)]
pub struct AxisLabel {
    pub text: String,
    pub x: f64,
    pub y: f64,
}

/// Formats an axis coordinate with the precision implied by `step`.
#[must_use]
pub fn format_coordinate(value: f32, step: f32) -> String {
    let value = if value.abs() < step * 1e-4 {
        0.0
    } else {
        value
    };
    if value.abs() >= 1e6 || (value != 0.0 && value.abs() < 1e-4) {
        return scientific_coordinate(value);
    }
    let decimals = if step >= 1.0 {
        0
    } else if step >= 0.1 {
        1
    } else if step >= 0.01 {
        2
    } else if step >= 0.001 {
        3
    } else if step >= 0.0001 {
        4
    } else if step >= 0.00001 {
        5
    } else {
        6
    };
    let fixed = format!("{value:.decimals$}");
    if decimals == 0 {
        fixed
    } else {
        fixed.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

fn scientific_coordinate(value: f32) -> String {
    let formatted = format!("{value:.3e}");
    let Some((mantissa, exponent)) = formatted.split_once('e') else {
        return formatted;
    };
    let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
    let exponent = exponent.parse::<i32>().unwrap_or_default();
    format!("{mantissa}e{exponent}")
}

/// Computes the axis tick labels for a view, matching the canvas overlay.
///
/// `area` is the pixel rectangle the labels are kept inside; the SVG export
/// uses the whole viewport and the desktop canvas uses its central panel.
/// Horizontal inset kept between axis labels and the edge of the label area.
const AXIS_LABEL_MARGIN: f64 = 16.0;

#[must_use]
pub fn axis_labels(view: &ViewSpec, area: LabelArea) -> Vec<AxisLabel> {
    let geometry = AxisGeometry::new(view, area);
    let mut labels = Vec::new();
    geometry.extend_x_labels(&mut labels);
    geometry.extend_y_labels(&mut labels);
    labels
}

/// Pixel-space values shared by the two axis passes.
struct AxisGeometry<'a> {
    view: &'a ViewSpec,
    area: LabelArea,
    scale: f32,
    window_width: f32,
    window_height: f32,
    grid: f32,
    step: f32,
    first_x: f32,
    first_y: f32,
    right: f32,
    top: f32,
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "Tick indices are small counters and the view is a canvas-scale f32."
)]
impl AxisGeometry<'_> {
    fn new(view: &ViewSpec, area: LabelArea) -> AxisGeometry<'_> {
        let (left, right, bottom, top) = view.bounds();
        let scale = view.world_per_pixel as f32;
        let grid = grid_step(scale);
        let step = nice_step((70.0 * scale).max(grid));
        AxisGeometry {
            view,
            area,
            scale,
            grid,
            step,
            window_width: (view.half_width * 2.0 / view.world_per_pixel) as f32,
            window_height: (view.half_height * 2.0 / view.world_per_pixel) as f32,
            first_x: (left as f32 / step).ceil() * step,
            first_y: (bottom as f32 / step).ceil() * step,
            right: right as f32,
            top: top as f32,
        }
    }

    fn extend_x_labels(&self, labels: &mut Vec<AxisLabel>) {
        let x_axis_y = self.area.top as f32
            + self.window_height / 2.0
            + self.view.center_y as f32 / self.scale;
        let label_y = if f64::from(x_axis_y) < self.area.top {
            self.area.top + 2.0
        } else if f64::from(x_axis_y) > self.area.bottom {
            self.area.bottom - 16.0
        } else {
            f64::from(x_axis_y) + 3.0
        };
        for index in 0..=((self.right - self.first_x) / self.step).floor().max(0.0) as usize {
            let value = self.first_x + index as f32 * self.step;
            if value.abs() < self.grid * 0.5 {
                continue;
            }
            let screen_x = self.area.left as f32
                + self.window_width / 2.0
                + (value - self.view.center_x as f32) / self.scale;
            let visible = (self.area.left + AXIS_LABEL_MARGIN
                ..=self.area.right - AXIS_LABEL_MARGIN)
                .contains(&f64::from(screen_x));
            if !visible {
                continue;
            }
            labels.push(AxisLabel {
                text: format_coordinate(value, self.step),
                x: f64::from(screen_x + 3.0),
                y: label_y,
            });
        }
    }

    fn extend_y_labels(&self, labels: &mut Vec<AxisLabel>) {
        let y_axis_x = self.area.left as f32 + self.window_width / 2.0
            - self.view.center_x as f32 / self.scale;
        let label_x = if f64::from(y_axis_x) < self.area.left {
            self.area.left + 2.0
        } else if f64::from(y_axis_x) > self.area.right {
            self.area.right - 50.0
        } else {
            f64::from(y_axis_x) + 3.0
        };
        for index in 0..=((self.top - self.first_y) / self.step).floor().max(0.0) as usize {
            let value = self.first_y + index as f32 * self.step;
            if value.abs() < self.grid * 0.5 {
                continue;
            }
            let screen_y = self.area.top as f32 + self.window_height / 2.0
                - (value - self.view.center_y as f32) / self.scale;
            let visible = (self.area.top + AXIS_LABEL_MARGIN
                ..=self.area.bottom - AXIS_LABEL_MARGIN)
                .contains(&f64::from(screen_y));
            if !visible {
                continue;
            }
            labels.push(AxisLabel {
                text: format_coordinate(value, self.step),
                x: label_x,
                y: f64::from(screen_y - 8.0),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LabelArea, ViewSpec, axis_labels};

    const OFFSET_AREA: LabelArea = LabelArea {
        left: 224.0,
        right: 1224.0,
        top: 94.0,
        bottom: 1094.0,
    };

    fn view(center_x: f64, center_y: f64) -> ViewSpec {
        ViewSpec {
            center_x,
            center_y,
            half_width: 10.0,
            half_height: 10.0,
            world_per_pixel: 0.02,
            ..ViewSpec::default()
        }
    }

    fn view_for_area(area: LabelArea, center_x: f64, center_y: f64, scale: f64) -> ViewSpec {
        ViewSpec {
            center_x,
            center_y,
            half_width: (area.right - area.left) * scale / 2.0,
            half_height: (area.bottom - area.top) * scale / 2.0,
            world_per_pixel: scale,
            ..ViewSpec::default()
        }
    }

    fn assert_label_origins_inside_area(area: LabelArea, labels: &[super::AxisLabel]) {
        assert_ne!(labels.len(), 0);
        for label in labels {
            assert!(
                (area.left..=area.right).contains(&label.x),
                "{} x={} outside [{}, {}]",
                label.text,
                label.x,
                area.left,
                area.right,
            );
            assert!(
                (area.top..=area.bottom).contains(&label.y),
                "{} y={} outside [{}, {}]",
                label.text,
                label.y,
                area.top,
                area.bottom,
            );
        }
    }

    #[test]
    fn axis_labels_use_the_absolute_label_area_origin() {
        let labels = axis_labels(&view(1.0, -2.0), OFFSET_AREA);
        assert_label_origins_inside_area(OFFSET_AREA, &labels);

        let expected_x_axis_label_y = OFFSET_AREA.top + 400.0 + 3.0;
        assert!(
            labels
                .iter()
                .any(|label| (label.y - expected_x_axis_label_y).abs() < f64::EPSILON),
            "x-axis labels did not follow the pane origin: {labels:?}",
        );

        let expected_y_axis_label_x = OFFSET_AREA.left + 450.0 + 3.0;
        assert!(
            labels
                .iter()
                .any(|label| (label.x - expected_y_axis_label_x).abs() < f64::EPSILON),
            "y-axis labels did not follow the pane origin: {labels:?}",
        );
    }

    #[test]
    fn x_axis_labels_follow_the_edge_when_axis_is_outside() {
        for (center_y, expected_y) in [
            (-20.0, OFFSET_AREA.top + 2.0),
            (20.0, OFFSET_AREA.bottom - 16.0),
        ] {
            let labels = axis_labels(&view(0.0, center_y), OFFSET_AREA);
            assert_label_origins_inside_area(OFFSET_AREA, &labels);
            assert!(
                labels
                    .first()
                    .is_some_and(|label| (label.y - expected_y).abs() < f64::EPSILON),
                "x-axis edge placement for center_y={center_y}: {labels:?}",
            );
        }
    }

    #[test]
    fn y_axis_labels_follow_the_edge_when_axis_is_outside() {
        for (center_x, expected_x) in [
            (20.0, OFFSET_AREA.left + 2.0),
            (-20.0, OFFSET_AREA.right - 50.0),
        ] {
            let labels = axis_labels(&view(center_x, 0.0), OFFSET_AREA);
            assert_label_origins_inside_area(OFFSET_AREA, &labels);
            assert!(
                labels
                    .last()
                    .is_some_and(|label| (label.x - expected_x).abs() < f64::EPSILON),
                "y-axis edge placement for center_x={center_x}: {labels:?}",
            );
        }
    }

    #[test]
    fn axis_labels_keep_each_pane_origin_at_multiple_scales() {
        let panes = [
            OFFSET_AREA,
            LabelArea {
                left: 724.0,
                right: 1224.0,
                ..OFFSET_AREA
            },
        ];
        for (scale, center_x, center_y) in [(0.01, 1.25, -0.75), (0.1, -3.0, 4.0)] {
            for area in panes {
                let view = view_for_area(area, center_x, center_y, scale);
                let labels = axis_labels(&view, area);
                assert_label_origins_inside_area(area, &labels);

                let expected_x_axis_y =
                    area.top + (area.bottom - area.top) / 2.0 + center_y / scale + 3.0;
                assert!(
                    labels
                        .iter()
                        .any(|label| (label.y - expected_x_axis_y).abs() < 1e-9),
                    "x-axis labels lost pane origin at scale={scale}, area={area:?}: {labels:?}",
                );

                let expected_y_axis_x =
                    area.left + (area.right - area.left) / 2.0 - center_x / scale + 3.0;
                assert!(
                    labels
                        .iter()
                        .any(|label| (label.x - expected_y_axis_x).abs() < 1e-9),
                    "y-axis labels lost pane origin at scale={scale}, area={area:?}: {labels:?}",
                );
            }
        }
    }
}

/// Accumulates an axis-aligned bounding box in world coordinates.
#[derive(Clone, Copy, Debug, Default)]
pub struct Bounds2 {
    left: f64,
    right: f64,
    bottom: f64,
    top: f64,
    any: bool,
}

impl Bounds2 {
    /// Includes one finite point.
    pub fn include(&mut self, x: f64, y: f64) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        if self.any {
            self.left = f64::min(self.left, x);
            self.right = f64::max(self.right, x);
            self.bottom = f64::min(self.bottom, y);
            self.top = f64::max(self.top, y);
        } else {
            self.left = x;
            self.right = x;
            self.bottom = y;
            self.top = y;
            self.any = true;
        }
    }

    /// Includes a rectangle given as `(left, right, bottom, top)`.
    pub fn include_box(&mut self, bounds: (f64, f64, f64, f64)) {
        self.include(bounds.0, bounds.2);
        self.include(bounds.1, bounds.3);
    }

    /// Includes the exact bounding box of a counterclockwise circular arc.
    pub fn include_arc(&mut self, center: (f64, f64), start: (f64, f64), end: (f64, f64)) {
        let radius = (start.0 - center.0).hypot(start.1 - center.1);
        if radius <= f64::EPSILON {
            self.include(center.0, center.1);
            return;
        }
        self.include(start.0, start.1);
        self.include(end.0, end.1);
        let start_angle = (start.1 - center.1).atan2(start.0 - center.0);
        let mut sweep = (end.1 - center.1).atan2(end.0 - center.0) - start_angle;
        while sweep <= 0.0 {
            sweep += std::f64::consts::TAU;
        }
        for crossing in [
            0.0,
            std::f64::consts::FRAC_PI_2,
            std::f64::consts::PI,
            3.0 * std::f64::consts::FRAC_PI_2,
        ] {
            let mut offset = crossing - start_angle;
            while offset < 0.0 {
                offset += std::f64::consts::TAU;
            }
            if offset <= sweep {
                self.include(
                    center.0 + radius * crossing.cos(),
                    center.1 + radius * crossing.sin(),
                );
            }
        }
    }

    /// Returns `(left, right, bottom, top)` if anything was included.
    #[must_use]
    pub fn tuple(self) -> Option<(f64, f64, f64, f64)> {
        self.any
            .then_some((self.left, self.right, self.bottom, self.top))
    }
}
