use bevy_egui::egui;

/// Background behind the tabs, a shade below the panel surface.
pub(crate) fn tab_strip_fill(visuals: &egui::Visuals) -> egui::Color32 {
    shade(visuals.panel_fill, 0.80)
}

/// Tab fill: the active tab matches the content region, inactive ones are darker.
pub(crate) fn tab_fill(visuals: &egui::Visuals, active: bool) -> egui::Color32 {
    if active {
        visuals.panel_fill
    } else {
        shade(visuals.panel_fill, 0.90)
    }
}

/// Darkens a color by multiplying its channels.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Shaded channels are clamped to 0..=255 before the cast."
)]
fn shade(color: egui::Color32, factor: f32) -> egui::Color32 {
    let channel = |value: u8| (f32::from(value) * factor).round().clamp(0.0, 255.0) as u8;
    egui::Color32::from_rgb(channel(color.r()), channel(color.g()), channel(color.b()))
}
