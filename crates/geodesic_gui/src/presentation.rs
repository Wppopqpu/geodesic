use crate::command::execute_project_command;
use crate::state::{GuiState, MessageType};
use bevy::prelude::{Color, Query, Window, With};
use bevy::window::{PrimaryWindow, WindowTheme};
use bevy_egui::egui;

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
        state.set_error(state.text("invalid-lisp-draft"));
        return;
    }
    let command = std::mem::take(&mut state.command);
    state.history_cursor = None;
    state.completion.query.clear();
    let input = command.trim().trim_start_matches(':');
    let (message_type, message) = match input {
        "undo" => {
            if state.undo_last() {
                (MessageType::Info, state.text("undone"))
            } else {
                (MessageType::Error, state.text("nothing-to-undo"))
            }
        }
        "redo" => {
            if state.redo_last() {
                (MessageType::Info, state.text("redone"))
            } else {
                (MessageType::Error, state.text("nothing-to-redo"))
            }
        }
        _ if input.split_whitespace().next() == Some("export") => {
            (MessageType::Info, request_export(state, input))
        }
        _ => match execute_project_command(state, &command) {
            Ok(message) => (MessageType::Info, message),
            Err(error) => (
                MessageType::Error,
                state.text_args("error-prefix", &[("error", error)]),
            ),
        },
    };
    state.set_message(message_type, message);
    if state.message_type != MessageType::Error {
        state.sync_lisp_draft();
    }
    if !command.trim().is_empty() {
        state.command_history.push(command);
    }
    state.command_bar_visible = false;
}

fn request_export(state: &mut GuiState, input: &str) -> String {
    let words: Vec<_> = input.split_whitespace().collect();
    let format = match words.get(1) {
        Some(&"svg") => Some(crate::ExportFormat::Svg),
        Some(&"png") => Some(crate::ExportFormat::Png),
        _ => None,
    };
    let target = match words.as_slice() {
        [_, _] => Some(crate::FileTarget::Current),
        [_, _, "as"] => Some(crate::FileTarget::New),
        _ => None,
    };
    match (format, target) {
        (Some(format), Some(target)) => {
            state.export_request = Some((format, target));
            state.text("export-requested")
        }
        _ => state.text("export-usage"),
    }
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
    pane_view: crate::state::PaneView,
    palette: CanvasPalette,
    typesetting: &crate::math::MathTypesetting,
    show_axes: bool,
) {
    if !show_axes {
        return;
    }
    let Some(font) = typesetting.font.as_ref() else {
        return;
    };
    let view = crate::geodesic_presentation::ViewSpec {
        center_x: f64::from(pane_view.translation.x),
        center_y: f64::from(pane_view.translation.y),
        half_width: f64::from(canvas_rect.width() / 2.0 * pane_view.scale),
        half_height: f64::from(canvas_rect.height() / 2.0 * pane_view.scale),
        world_per_pixel: f64::from(pane_view.scale),
        chrome: None,
    };
    let area = crate::geodesic_presentation::LabelArea {
        left: f64::from(canvas_rect.left()),
        right: f64::from(canvas_rect.right()),
        top: f64::from(canvas_rect.top()),
        bottom: f64::from(canvas_rect.bottom()),
    };
    let axis_color = palette.axis_text;
    for label in crate::geodesic_presentation::axis_labels(&view, area) {
        let size = crate::math::latex_size(font, &label.text, 11, axis_color).unwrap_or_default();
        let position = clamp_label_position(
            egui::pos2(label.x as f32, label.y as f32),
            size,
            canvas_rect,
        );
        crate::math::paint_latex_at(painter, font, &label.text, 11, axis_color, position);
    }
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

pub(crate) fn apply_theme(context: &egui::Context, system_theme: Option<WindowTheme>) {
    let mut visuals = match resolved_visuals(system_theme) {
        egui::Theme::Light => egui::Visuals::light(),
        egui::Theme::Dark => {
            let mut visuals = egui::Visuals::dark();
            visuals.weak_text_color = Some(egui::Color32::from_gray(215));
            visuals
        }
    };
    let emphasis = egui_color(crate::geodesic_document::flandre::EMPHASIS);
    visuals.selection.bg_fill =
        egui::Color32::from_rgba_unmultiplied(emphasis.r(), emphasis.g(), emphasis.b(), 112);
    visuals.selection.stroke = egui::Stroke::new(1.5, emphasis);
    context.set_visuals(visuals);
}

fn resolved_visuals(system_theme: Option<WindowTheme>) -> egui::Theme {
    match system_theme.unwrap_or(WindowTheme::Light) {
        WindowTheme::Light => egui::Theme::Light,
        WindowTheme::Dark => egui::Theme::Dark,
    }
}

/// Marker for a platform which has not reported its theme yet.
const THEME_UNKNOWN: u8 = 0;
const THEME_LIGHT: u8 = 1;
const THEME_DARK: u8 = 2;

/// The last theme reported by the host platform.
///
/// Android cannot expose its night mode through winit, so `MainActivity`
/// forwards it over JNI. The value is read every frame, which makes a platform
/// callback take effect live.
static SYSTEM_THEME_HINT: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(THEME_UNKNOWN);

/// Records whether the host platform currently uses its light theme.
///
/// This hint takes precedence over the window theme and the Unix desktop
/// detection; it stays unknown until a platform reports one.
pub fn set_system_theme_hint(light: bool) {
    store_system_theme_hint(Some(if light {
        WindowTheme::Light
    } else {
        WindowTheme::Dark
    }));
}

fn store_system_theme_hint(theme: Option<WindowTheme>) {
    let state = match theme {
        Some(WindowTheme::Light) => THEME_LIGHT,
        Some(WindowTheme::Dark) => THEME_DARK,
        None => THEME_UNKNOWN,
    };
    SYSTEM_THEME_HINT.store(state, std::sync::atomic::Ordering::Relaxed);
}

fn system_theme_hint() -> Option<WindowTheme> {
    match SYSTEM_THEME_HINT.load(std::sync::atomic::Ordering::Relaxed) {
        THEME_LIGHT => Some(WindowTheme::Light),
        THEME_DARK => Some(WindowTheme::Dark),
        _ => None,
    }
}

/// Resolves the system theme from the window, with the Unix desktop fallback.
pub(crate) fn system_theme(windows: &Query<&Window, With<PrimaryWindow>>) -> Option<WindowTheme> {
    resolve_system_theme(system_theme_hint(), unix_system_theme, || {
        windows.single().ok().and_then(|window| window.window_theme)
    })
}

/// Resolves the theme sources in priority order: platform hint, desktop
/// settings, then the window. The fallbacks stay lazy so an available hint
/// skips detection entirely.
fn resolve_system_theme(
    hint: Option<WindowTheme>,
    desktop: impl FnOnce() -> Option<WindowTheme>,
    window: impl FnOnce() -> Option<WindowTheme>,
) -> Option<WindowTheme> {
    hint.or_else(desktop).or_else(window)
}

/// Theme-dependent colors of the canvas drawing surface.
#[derive(Clone, Copy, Debug, PartialEq)]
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

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Clamped color channels are exactly representable as u8."
)]
fn palette_hex(color: Color) -> String {
    let color = color.to_srgba();
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        channel(color.red),
        channel(color.green),
        channel(color.blue),
    )
}

/// Mirrors one pane's view and the canvas palette into an SVG export view.
pub(crate) fn canvas_view(
    pane_size: bevy::math::Vec2,
    translation: bevy::math::Vec2,
    scale: f32,
    system_theme: Option<WindowTheme>,
    canvas: crate::geodesic_document::CanvasSettings,
) -> crate::geodesic_presentation::ViewSpec {
    let palette = canvas_palette(system_theme);
    crate::geodesic_presentation::ViewSpec {
        center_x: f64::from(translation.x),
        center_y: f64::from(translation.y),
        half_width: f64::from(pane_size.x / 2.0 * scale),
        half_height: f64::from(pane_size.y / 2.0 * scale),
        world_per_pixel: f64::from(scale),
        chrome: Some(crate::geodesic_presentation::CanvasChrome {
            background: palette_hex(palette.background),
            grid: palette_hex(palette.grid),
            axes: palette_hex(palette.axes),
            text_color: hex_color(palette.axis_text),
            show_grid: canvas.grid,
            show_axes: canvas.axes,
        }),
    }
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
    use super::{
        apply_theme, canvas_palette, egui_color, resolve_system_theme, resolved_visuals,
        set_system_theme_hint, store_system_theme_hint, system_theme_hint, theme_from_desktop,
    };
    use bevy::window::WindowTheme;
    use bevy_egui::egui;

    #[test]
    fn export_commands_select_format_and_destination() {
        for (input, format, target) in [
            (
                ":export svg",
                crate::ExportFormat::Svg,
                crate::FileTarget::Current,
            ),
            (
                ":export png",
                crate::ExportFormat::Png,
                crate::FileTarget::Current,
            ),
            (
                ":export svg as",
                crate::ExportFormat::Svg,
                crate::FileTarget::New,
            ),
            (
                ":export png as",
                crate::ExportFormat::Png,
                crate::FileTarget::New,
            ),
        ] {
            let mut state = crate::state::GuiState {
                command: input.to_owned(),
                ..Default::default()
            };
            super::submit_command(&mut state);
            assert_eq!(state.export_request, Some((format, target)), "{input}");
        }
        let mut state = crate::state::GuiState {
            command: ":export png unknown".to_owned(),
            ..Default::default()
        };
        super::submit_command(&mut state);
        assert!(state.export_request.is_none());
        assert!(state.message.starts_with("error:"));
    }

    #[test]
    fn platform_theme_hint_takes_precedence_over_desktop_and_window() {
        assert_eq!(
            resolve_system_theme(
                Some(WindowTheme::Dark),
                || Some(WindowTheme::Light),
                || Some(WindowTheme::Light),
            ),
            Some(WindowTheme::Dark),
        );
        assert_eq!(
            resolve_system_theme(
                None,
                || Some(WindowTheme::Dark),
                || { Some(WindowTheme::Light) }
            ),
            Some(WindowTheme::Dark),
        );
        assert_eq!(
            resolve_system_theme(None, || None, || Some(WindowTheme::Light)),
            Some(WindowTheme::Light),
        );
        assert_eq!(resolve_system_theme(None, || None, || None), None);
    }

    #[test]
    fn platform_theme_hint_reports_unknown_light_and_dark() {
        // Tests in this binary share the hint; no other test reads it.
        store_system_theme_hint(None);
        assert_eq!(system_theme_hint(), None);
        set_system_theme_hint(true);
        assert_eq!(system_theme_hint(), Some(WindowTheme::Light));
        set_system_theme_hint(false);
        assert_eq!(system_theme_hint(), Some(WindowTheme::Dark));
        store_system_theme_hint(None);
        assert_eq!(system_theme_hint(), None);
    }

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
            Some(WindowTheme::Dark),
        );
        assert_eq!(
            theme_from_desktop(Some("Adwaita-dark"), Some("'prefer-light'")),
            Some(WindowTheme::Light),
        );
        assert_eq!(
            theme_from_desktop(Some("Adwaita-dark"), None),
            Some(WindowTheme::Dark),
        );
        assert_eq!(theme_from_desktop(Some("Adwaita"), None), None);
        assert_eq!(theme_from_desktop(None, Some("'default'")), None);
    }

    #[test]
    fn system_theme_tracks_the_window_theme() {
        assert_eq!(resolved_visuals(Some(WindowTheme::Dark)), egui::Theme::Dark);
        assert_eq!(
            resolved_visuals(Some(WindowTheme::Light)),
            egui::Theme::Light,
        );
        assert_eq!(resolved_visuals(None), egui::Theme::Light);
    }

    #[test]
    fn dark_theme_uses_high_contrast_weak_text_and_keeps_selection_emphasis() {
        let context = egui::Context::default();

        apply_theme(&context, Some(WindowTheme::Dark));

        let visuals = context.style_of(context.theme()).visuals.clone();
        let emphasis = egui_color(crate::geodesic_document::flandre::EMPHASIS);
        assert_eq!(visuals.weak_text_color, Some(egui::Color32::from_gray(215)));
        assert_eq!(
            visuals.selection.bg_fill,
            egui::Color32::from_rgba_unmultiplied(emphasis.r(), emphasis.g(), emphasis.b(), 112),
        );
        assert_eq!(visuals.selection.stroke, egui::Stroke::new(1.5, emphasis));
    }

    #[test]
    fn light_theme_keeps_the_default_weak_text_color() {
        let context = egui::Context::default();
        let expected = egui::Visuals::light().weak_text_color;

        apply_theme(&context, Some(WindowTheme::Light));

        assert_eq!(
            context.style_of(context.theme()).visuals.weak_text_color,
            expected,
        );
    }
}
