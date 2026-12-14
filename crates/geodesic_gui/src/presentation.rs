use bevy::prelude::{Camera2d, Color, Projection, Query, Transform, Window, With};
use bevy::window::{PrimaryWindow, WindowTheme};
use bevy_egui::egui;

use crate::{
    canvas::{grid_step, nice_step, visible_world_bounds},
    command::execute_project_command,
    state::GuiState,
};

pub(crate) fn wrapped_text_height(
    context: &egui::Context,
    text: &str,
    available_width: f32,
    style: &egui::TextStyle,
) -> f32 {
    let font = style.resolve(context.style_of(context.theme()).as_ref());
    let galley = context.fonts_mut(|fonts| {
        fonts.layout(
            text.to_owned(),
            font,
            egui::Color32::PLACEHOLDER,
            available_width.max(1.0),
        )
    });
    galley.size().y
}

pub(crate) fn submit_command(state: &mut GuiState) {
    if !state.project_is_editable() {
        "error: resolve or discard the invalid Lisp draft first".clone_into(&mut state.message);
        return;
    }
    let command = std::mem::take(&mut state.command);
    if !command.trim().is_empty() {
        state.command_history.push(command.clone());
    }
    state.history_cursor = None;
    state.completion_query.clear();
    state.message = match command.trim().trim_start_matches(':') {
        "undo" => {
            if state.undo_last() {
                "undone".to_owned()
            } else {
                "error: nothing to undo".to_owned()
            }
        }
        "redo" => {
            if state.redo_last() {
                "redone".to_owned()
            } else {
                "error: nothing to redo".to_owned()
            }
        }
        _ => execute_project_command(&mut state.project, &command)
            .unwrap_or_else(|error| format!("error: {error}")),
    };
    if !state.message.starts_with("error:") {
        state.sync_lisp_draft();
    }
    state.command_bar_visible = false;
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Axis labels use the f32 coordinates of the Bevy canvas."
)]
pub(crate) fn draw_axis_labels(
    painter: &egui::Painter,
    canvas_rect: egui::Rect,
    windows: &Query<&Window, With<PrimaryWindow>>,
    camera: &Query<(&Transform, &Projection), With<Camera2d>>,
) {
    let Some((left, right, bottom, top, scale)) = visible_world_bounds(windows, camera) else {
        return;
    };
    let Ok(window) = windows.single() else {
        return;
    };
    let Ok((transform, Projection::Orthographic(orthographic))) = camera.single() else {
        return;
    };
    let grid_step = grid_step(scale);
    let label_step = nice_step((70.0 * scale).max(grid_step));
    let first_x = (left / label_step).ceil() * label_step;
    let first_y = (bottom / label_step).ceil() * label_step;
    let axis_color = canvas_palette(system_theme(windows)).axis_text;

    let x_axis_y = world_to_screen_y(
        0.0,
        transform.translation.y,
        window.height(),
        orthographic.scale,
    );
    let y_axis_x = window.width() / 2.0 - transform.translation.x / orthographic.scale;
    let label_margin = 16.0;
    let x_label_y = if x_axis_y < canvas_rect.top() {
        canvas_rect.top() + 2.0
    } else if x_axis_y > canvas_rect.bottom() {
        canvas_rect.bottom() - 16.0
    } else {
        x_axis_y + 3.0
    };
    for index in 0..=((right - first_x) / label_step).floor().max(0.0) as usize {
        let value = first_x + index as f32 * label_step;
        if value.abs() < grid_step * 0.5 {
            continue;
        }
        let screen_x =
            window.width() / 2.0 + (value - transform.translation.x) / orthographic.scale;
        if !(canvas_rect.left() + label_margin..=canvas_rect.right() - label_margin)
            .contains(&screen_x)
        {
            continue;
        }
        axis_label(
            painter,
            canvas_rect,
            egui::pos2(screen_x + 3.0, x_label_y),
            value,
            label_step,
            axis_color,
            "x",
        );
    }
    let y_label_x = if y_axis_x < canvas_rect.left() {
        canvas_rect.left() + 2.0
    } else if y_axis_x > canvas_rect.right() {
        canvas_rect.right() - 50.0
    } else {
        y_axis_x + 3.0
    };
    for index in 0..=((top - first_y) / label_step).floor().max(0.0) as usize {
        let value = first_y + index as f32 * label_step;
        if value.abs() < grid_step * 0.5 {
            continue;
        }
        let screen_y = world_to_screen_y(
            value,
            transform.translation.y,
            window.height(),
            orthographic.scale,
        );
        if !(canvas_rect.top() + label_margin..=canvas_rect.bottom() - label_margin)
            .contains(&screen_y)
        {
            continue;
        }
        axis_label(
            painter,
            canvas_rect,
            egui::pos2(y_label_x, screen_y - 8.0),
            value,
            label_step,
            axis_color,
            "y",
        );
    }
}

pub(crate) fn world_to_screen_y(
    world_y: f32,
    camera_y: f32,
    screen_height: f32,
    scale: f32,
) -> f32 {
    screen_height / 2.0 - (world_y - camera_y) / scale
}

fn axis_label(
    painter: &egui::Painter,
    canvas_rect: egui::Rect,
    position: egui::Pos2,
    value: f32,
    step: f32,
    color: egui::Color32,
    _axis: &str,
) {
    let font = egui::FontId::proportional(11.0);
    let galley = painter.layout_no_wrap(format_coordinate(value, step), font, color);
    let position = clamp_label_position(position, galley.size(), canvas_rect);
    painter
        .with_clip_rect(canvas_rect)
        .galley(position, galley, color);
}

pub(crate) fn clamp_label_position(
    position: egui::Pos2,
    text_size: egui::Vec2,
    bounds: egui::Rect,
) -> egui::Pos2 {
    let max_x = (bounds.right() - text_size.x).max(bounds.left());
    let max_y = (bounds.bottom() - text_size.y).max(bounds.top());
    egui::pos2(
        position.x.clamp(bounds.left(), max_x),
        position.y.clamp(bounds.top(), max_y),
    )
}

pub(crate) fn format_coordinate(value: f32, step: f32) -> String {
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

pub(crate) fn apply_theme(context: &egui::Context, system_theme: Option<WindowTheme>) {
    context.set_visuals(match resolved_visuals(system_theme) {
        egui::Theme::Light => egui::Visuals::light(),
        egui::Theme::Dark => egui::Visuals::dark(),
    });
}

fn resolved_visuals(system_theme: Option<WindowTheme>) -> egui::Theme {
    match system_theme.unwrap_or(WindowTheme::Light) {
        WindowTheme::Light => egui::Theme::Light,
        WindowTheme::Dark => egui::Theme::Dark,
    }
}

/// Resolves the system theme from the window, with the Unix desktop fallback.
pub(crate) fn system_theme(windows: &Query<&Window, With<PrimaryWindow>>) -> Option<WindowTheme> {
    unix_system_theme().or_else(|| windows.single().ok().and_then(|window| window.window_theme))
}

/// Theme-dependent colors of the canvas drawing surface.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct CanvasPalette {
    pub(crate) background: Color,
    pub(crate) grid: Color,
    pub(crate) axes: Color,
    pub(crate) axis_text: egui::Color32,
}

/// Returns the canvas colors for a resolved theme.
pub(crate) fn canvas_palette(system_theme: Option<WindowTheme>) -> CanvasPalette {
    match resolved_visuals(system_theme) {
        egui::Theme::Light => CanvasPalette {
            background: Color::srgb(0.97, 0.97, 0.98),
            grid: Color::srgb(0.88, 0.88, 0.9),
            axes: Color::srgb(0.35, 0.35, 0.4),
            axis_text: egui::Color32::from_rgb(85, 85, 95),
        },
        egui::Theme::Dark => CanvasPalette {
            background: Color::srgb(0.91, 0.91, 0.93),
            grid: Color::srgb(0.79, 0.79, 0.82),
            axes: Color::srgb(0.35, 0.35, 0.4),
            axis_text: egui::Color32::from_rgb(85, 85, 95),
        },
    }
}

/// Detects the desktop color scheme when the window system does not report it.
///
/// Wayland compositors generally expose no window theme to winit, so Unix
/// reads the GTK color-scheme setting (or the `GTK_THEME` override) once.
pub(crate) fn unix_system_theme() -> Option<WindowTheme> {
    static THEME: std::sync::OnceLock<Option<WindowTheme>> = std::sync::OnceLock::new();
    *THEME.get_or_init(|| {
        if !cfg!(unix) {
            return None;
        }
        let gtk_theme = std::env::var("GTK_THEME").ok();
        let color_scheme = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "color-scheme"])
            .output()
            .ok()
            .and_then(|output| String::from_utf8(output.stdout).ok());
        theme_from_desktop(gtk_theme.as_deref(), color_scheme.as_deref())
    })
}

fn theme_from_desktop(gtk_theme: Option<&str>, color_scheme: Option<&str>) -> Option<WindowTheme> {
    if let Some(color_scheme) = color_scheme {
        if color_scheme.contains("prefer-dark") {
            return Some(WindowTheme::Dark);
        }
        if color_scheme.contains("prefer-light") {
            return Some(WindowTheme::Light);
        }
    }
    let gtk_theme = gtk_theme?.to_ascii_lowercase();
    if gtk_theme.contains("dark") {
        Some(WindowTheme::Dark)
    } else if gtk_theme.contains("light") {
        Some(WindowTheme::Light)
    } else {
        None
    }
}

pub(crate) fn egui_color(color: &str) -> egui::Color32 {
    let [red, green, blue] = rgb(color);
    egui::Color32::from_rgb(red, green, blue)
}

pub(crate) fn bevy_color(color: &str) -> Color {
    let [red, green, blue] = rgb(color);
    Color::srgb_u8(red, green, blue)
}

pub(crate) fn hex_color(color: egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}

pub(crate) fn rgb(color: &str) -> [u8; 3] {
    if color.len() == 7 && color.starts_with('#') {
        let parse = |range| u8::from_str_radix(&color[range], 16).unwrap_or_default();
        [parse(1..3), parse(3..5), parse(5..7)]
    } else {
        [21, 101, 192]
    }
}

#[cfg(test)]
mod tests {
    use super::{canvas_palette, resolved_visuals, theme_from_desktop};
    use bevy::window::WindowTheme;
    use bevy_egui::egui;

    #[test]
    fn canvas_palette_tracks_the_system_theme() {
        let light = canvas_palette(Some(WindowTheme::Light));
        let dark = canvas_palette(Some(WindowTheme::Dark));
        assert_ne!(light.background, dark.background);
        // The dark theme keeps a light drawing surface, so axes stay dark
        // enough to read against it.
        assert!(dark.background.to_srgba().red > 0.8);
        assert!(dark.axes.to_srgba().red < 0.5);
    }

    #[test]
    fn desktop_theme_follows_the_color_scheme_then_the_gtk_theme() {
        assert_eq!(
            theme_from_desktop(Some("Adwaita-dark"), Some("'prefer-dark'")),
            Some(WindowTheme::Dark)
        );
        assert_eq!(
            theme_from_desktop(Some("Adwaita-dark"), Some("'prefer-light'")),
            Some(WindowTheme::Light)
        );
        assert_eq!(
            theme_from_desktop(Some("Adwaita-dark"), None),
            Some(WindowTheme::Dark)
        );
        assert_eq!(theme_from_desktop(Some("Adwaita"), None), None);
        assert_eq!(theme_from_desktop(None, Some("'default'")), None);
    }

    #[test]
    fn system_theme_tracks_the_window_theme() {
        assert_eq!(resolved_visuals(Some(WindowTheme::Dark)), egui::Theme::Dark);
        assert_eq!(
            resolved_visuals(Some(WindowTheme::Light)),
            egui::Theme::Light
        );
        assert_eq!(resolved_visuals(None), egui::Theme::Light);
    }
}
