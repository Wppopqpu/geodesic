//! Loads the operating system's UI fonts into egui.
//!
//! On Unix fontconfig is the authority, so generic families are resolved with
//! `fc-match`, exactly as the user's shell command would resolve them. Other
//! platforms use `fontique`, which matches through CoreText and DirectWrite.

use std::sync::Arc;

use bevy_egui::{EguiContexts, egui};

/// Installs the system UI fonts on the primary egui context.
///
/// Families the system cannot resolve keep egui's bundled fonts, so the
/// application still starts without a usable system font database.
pub(crate) fn install_system_fonts(mut contexts: EguiContexts) {
    let Ok(context) = contexts.ctx_mut() else {
        return;
    };
    // The font database is expensive to load and is only needed when
    // fontconfig is unavailable, so it is created on first use.
    let mut fallback: Option<(fontique::Collection, fontique::SourceCache)> = None;
    let mut definitions = egui::FontDefinitions::default();
    for (name, family, generic, generic_name) in [
        (
            "system-proportional",
            egui::FontFamily::Proportional,
            fontique::GenericFamily::SansSerif,
            "sans-serif",
        ),
        (
            "system-monospace",
            egui::FontFamily::Monospace,
            fontique::GenericFamily::Monospace,
            "monospace",
        ),
    ] {
        let font = fontconfig_font(generic_name).or_else(|| {
            let (collection, source_cache) = fallback.get_or_insert_with(|| {
                (
                    fontique::Collection::new(fontique::CollectionOptions::default()),
                    fontique::SourceCache::new(fontique::SourceCacheOptions::default()),
                )
            });
            fontique_font(collection, source_cache, generic)
        });
        let Some(font) = font else {
            continue;
        };
        definitions
            .font_data
            .insert(name.to_owned(), Arc::new(font));
        definitions
            .families
            .entry(family)
            .or_default()
            .insert(0, name.to_owned());
    }
    context.set_fonts(definitions);
}

/// Resolves a generic family through fontconfig, the authority on Unix.
fn fontconfig_font(generic: &str) -> Option<egui::FontData> {
    if !cfg!(all(unix, not(target_os = "macos"))) {
        return None;
    }
    let output = std::process::Command::new("fc-match")
        .args(["-f", "%{file}|%{index}", generic])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let resolved = String::from_utf8(output.stdout).ok()?;
    let (path, index) = resolved.trim().split_once('|')?;
    let bytes = std::fs::read(path).ok()?;
    let mut font = egui::FontData::from_owned(bytes);
    font.index = index.parse().ok()?;
    Some(font)
}

fn fontique_font(
    collection: &mut fontique::Collection,
    source_cache: &mut fontique::SourceCache,
    generic: fontique::GenericFamily,
) -> Option<egui::FontData> {
    let mut query = collection.query(source_cache);
    query.set_families([fontique::QueryFamily::Generic(generic)]);
    let mut resolved = None;
    query.matches_with(|font| {
        resolved = Some(font_data(font));
        fontique::QueryStatus::Stop
    });
    resolved
}

/// Copies one matched face into egui, preserving its collection index.
fn font_data(font: &fontique::QueryFont) -> egui::FontData {
    let mut data = egui::FontData::from_owned(font.blob.as_ref().to_vec());
    data.index = font.index;
    data
}
