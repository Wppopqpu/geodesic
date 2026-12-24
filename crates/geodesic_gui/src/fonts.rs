//! System UI fonts and script fallbacks for egui.

use std::sync::Arc;

use bevy_egui::{EguiContexts, egui};
use skrifa::MetadataProvider as _;

// Representative characters drive discovery; they are not a guarantee of
// coverage for every character in a script.
const SAMPLES: &[(char, [u8; 4])] = &[
    ('中', *b"Hani"),
    ('あ', *b"Hira"),
    ('한', *b"Hang"),
    ('π', *b"Grek"),
    ('∈', *b"Zyyy"),
    ('≈', *b"Zyyy"),
    ('◀', *b"Zyyy"),
    ('▶', *b"Zyyy"),
    ('×', *b"Zyyy"),
    ('…', *b"Zyyy"),
    ('·', *b"Zyyy"),
    ('Ж', *b"Cyrl"),
    ('א', *b"Hebr"),
    ('م', *b"Arab"),
    ('अ', *b"Deva"),
    ('ก', *b"Thai"),
    ('ក', *b"Khmr"),
    ('က', *b"Mymr"),
    ('ა', *b"Geor"),
    ('հ', *b"Armn"),
];

/// Installs system faces without replacing egui's bundled fallback faces.
pub(crate) fn install_system_fonts(mut contexts: EguiContexts) {
    let Ok(context) = contexts.ctx_mut() else {
        return;
    };
    context.set_fonts(system_font_definitions());
}

fn system_font_definitions() -> egui::FontDefinitions {
    let mut definitions = egui::FontDefinitions::default();
    let mut database = None;
    let proportional = install_primary(
        &mut definitions,
        &mut database,
        "system-proportional",
        egui::FontFamily::Proportional,
        fontique::GenericFamily::SansSerif,
        "sans-serif",
    );
    let monospace = install_primary(
        &mut definitions,
        &mut database,
        "system-monospace",
        egui::FontFamily::Monospace,
        fontique::GenericFamily::Monospace,
        "monospace",
    );
    let mut covered: Vec<bool> = proportional
        .iter()
        .zip(&monospace)
        .map(|(proportional, monospace)| *proportional && *monospace)
        .collect();
    install_script_fallbacks(&mut definitions, &mut database, &mut covered);
    if cfg!(target_os = "android") {
        install_android_fallbacks(&mut definitions, &mut database, &mut covered);
    }
    definitions
}

fn install_primary(
    definitions: &mut egui::FontDefinitions,
    database: &mut Option<(fontique::Collection, fontique::SourceCache)>,
    name: &str,
    family: egui::FontFamily,
    generic: fontique::GenericFamily,
    generic_name: &str,
) -> Vec<bool> {
    let mut coverage = vec![false; SAMPLES.len()];
    let font = fontconfig_font(generic_name, None).or_else(|| {
        let (collection, cache) = font_database(database);
        generic_font(collection, cache, generic)
    });
    if let Some(font) = font {
        mark_coverage(&font, &mut coverage);
        definitions
            .font_data
            .insert(name.to_owned(), Arc::new(font));
        definitions
            .families
            .entry(family)
            .or_default()
            .insert(0, name.to_owned());
    }
    coverage
}

fn install_script_fallbacks(
    definitions: &mut egui::FontDefinitions,
    database: &mut Option<(fontique::Collection, fontique::SourceCache)>,
    covered: &mut [bool],
) {
    for (index, (character, script)) in SAMPLES.iter().enumerate() {
        if covered[index] {
            continue;
        }
        let candidate = fontconfig_font("sans-serif", Some(*character))
            .filter(|font| has_character(font, *character))
            .or_else(|| {
                let (collection, cache) = font_database(database);
                script_font(collection, cache, *script, *character)
            });
        if let Some(font) = candidate {
            add_fallback(definitions, font, covered);
        }
    }
}

/// Android's fontique backend may not associate unnamed fonts.xml entries
/// without postScriptName with a script.
fn install_android_fallbacks(
    definitions: &mut egui::FontDefinitions,
    database: &mut Option<(fontique::Collection, fontique::SourceCache)>,
    covered: &mut [bool],
) {
    for family in [
        "Noto Sans CJK SC",
        "Noto Sans CJK JP",
        "Noto Sans CJK KR",
        "Noto Sans CJK",
        "Droid Sans Fallback",
        "Noto Sans Symbols 2",
    ] {
        let (collection, cache) = font_database(database);
        let mut query = collection.query(cache);
        query.set_families([fontique::QueryFamily::Named(family)]);
        query.matches_with(|font| {
            if query_font_adds_coverage(font, covered)
                && let Some(data) = font_data(font.blob.as_ref().to_vec(), font.index)
            {
                add_fallback(definitions, data, covered);
            }
            fontique::QueryStatus::Continue
        });
    }
    file_fallbacks(
        definitions,
        covered,
        &[
            "/system/fonts/NotoSansCJK-Regular.ttc",
            "/product/fonts/NotoSansCJK-Regular.ttc",
            "/system/fonts/NotoSansSC-Regular.otf",
            "/product/fonts/NotoSansSC-Regular.otf",
            "/system/fonts/DroidSansFallback.ttf",
            "/system/fonts/NotoSansSymbols2-Regular.ttf",
        ],
    );
}

fn query_font_adds_coverage(font: &fontique::QueryFont, covered: &[bool]) -> bool {
    let Some(map) = font.charmap() else {
        return false;
    };
    SAMPLES
        .iter()
        .zip(covered)
        .any(|((character, _), covered)| {
            !covered && matches!(map.map(*character), Some(id) if id != 0)
        })
}

fn font_database(
    database: &mut Option<(fontique::Collection, fontique::SourceCache)>,
) -> &mut (fontique::Collection, fontique::SourceCache) {
    database.get_or_insert_with(|| {
        (
            fontique::Collection::new(fontique::CollectionOptions::default()),
            fontique::SourceCache::new(fontique::SourceCacheOptions::default()),
        )
    })
}

fn file_fallbacks(definitions: &mut egui::FontDefinitions, covered: &mut [bool], paths: &[&str]) {
    for path in paths {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        // The common Noto CJK collection places simplified Chinese at index 2.
        // Every candidate is independently parsed and checked, including on
        // devices with a different collection or a standalone font.
        for index in [2, 0, 1, 3, 4] {
            let Ok(face) = skrifa::FontRef::from_index(&bytes, index) else {
                continue;
            };
            if face_adds_coverage(&face, covered)
                && let Some(font) = font_data(bytes.clone(), index)
            {
                add_fallback(definitions, font, covered);
            }
        }
    }
}

fn face_adds_coverage(face: &skrifa::FontRef<'_>, covered: &[bool]) -> bool {
    let map = face.charmap();
    SAMPLES
        .iter()
        .zip(covered)
        .any(|((ch, _), covered)| !covered && matches!(map.map(*ch), Some(id) if id.to_u32() != 0))
}

fn has_character(font: &egui::FontData, character: char) -> bool {
    skrifa::FontRef::from_index(font.font.as_ref(), font.index)
        .ok()
        .and_then(|face| face.charmap().map(character))
        .is_some_and(|id| id.to_u32() != 0)
}

fn add_fallback(
    definitions: &mut egui::FontDefinitions,
    font: egui::FontData,
    covered: &mut [bool],
) {
    if !mark_coverage(&font, covered) {
        return;
    }
    let name = format!("system-fallback-{}", definitions.font_data.len());
    definitions.font_data.insert(name.clone(), Arc::new(font));
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        definitions
            .families
            .entry(family)
            .or_default()
            .push(name.clone());
    }
}

fn mark_coverage(font: &egui::FontData, covered: &mut [bool]) -> bool {
    let Ok(face) = skrifa::FontRef::from_index(font.font.as_ref(), font.index) else {
        return false;
    };
    let charmap = face.charmap();
    let mut improved = false;
    for ((character, _), already_covered) in SAMPLES.iter().zip(covered) {
        if !*already_covered && charmap.map(*character).is_some_and(|id| id.to_u32() != 0) {
            *already_covered = true;
            improved = true;
        }
    }
    improved
}

/// Reject data that egui's own parser cannot open, including bad TTC indices.
fn font_data(bytes: Vec<u8>, index: u32) -> Option<egui::FontData> {
    skrifa::FontRef::from_index(&bytes, index).ok()?;
    let mut font = egui::FontData::from_owned(bytes);
    font.index = index;
    Some(font)
}

/// On Linux fontconfig respects user configuration and locale.
fn fontconfig_font(generic: &str, character: Option<char>) -> Option<egui::FontData> {
    if !cfg!(all(
        unix,
        not(any(target_os = "macos", target_os = "android"))
    )) {
        return None;
    }
    let pattern = character.map_or_else(
        || generic.to_owned(),
        |character| format!("{generic}:charset={:x}", u32::from(character)),
    );
    let output = std::process::Command::new("fc-match")
        .args(["-f", "%{file}|%{index}", &pattern])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let resolved = String::from_utf8(output.stdout).ok()?;
    let (path, index) = resolved.trim().rsplit_once('|')?;
    font_file(std::path::Path::new(path), index.parse().ok()?)
}

fn font_file(path: &std::path::Path, index: u32) -> Option<egui::FontData> {
    font_data(std::fs::read(path).ok()?, index)
}

fn generic_font(
    collection: &mut fontique::Collection,
    cache: &mut fontique::SourceCache,
    generic: fontique::GenericFamily,
) -> Option<egui::FontData> {
    let mut query = collection.query(cache);
    query.set_families([fontique::QueryFamily::Generic(generic)]);
    let mut result = None;
    query.matches_with(|font| {
        result = font_data(font.blob.as_ref().to_vec(), font.index);
        if result.is_some() {
            fontique::QueryStatus::Stop
        } else {
            fontique::QueryStatus::Continue
        }
    });
    result
}

fn script_font(
    collection: &mut fontique::Collection,
    cache: &mut fontique::SourceCache,
    script: [u8; 4],
    character: char,
) -> Option<egui::FontData> {
    let mut query = collection.query(cache);
    query.set_fallbacks(fontique::FallbackKey::new(
        fontique::Script::from_bytes(script),
        None,
    ));
    let mut result = None;
    query.matches_with(|font| {
        if font
            .charmap()
            .and_then(|map| map.map(character))
            .is_some_and(|id| id != 0)
        {
            result = font_data(font.blob.as_ref().to_vec(), font.index);
        }
        if result.is_some() {
            fontique::QueryStatus::Stop
        } else {
            fontique::QueryStatus::Continue
        }
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_invalid_and_wrong_index_fonts() {
        assert!(font_file(std::path::Path::new("/not/a/geodesic/font"), 0).is_none());
        assert!(font_file(std::path::Path::new("/"), 0).is_none());
        assert!(font_data(b"not a font".to_vec(), 0).is_none());
        let bytes = crate::geodesic_presentation::TEX_GYRE_DEJAVU_MATH.to_vec();
        assert!(font_data(bytes.clone(), 0).is_some());
        assert!(font_data(bytes, u32::MAX).is_none());
    }

    #[test]
    fn fallback_is_appended_to_both_families_and_deduplicated_by_coverage() {
        let mut definitions = egui::FontDefinitions::default();
        let proportional = definitions.families[&egui::FontFamily::Proportional].clone();
        let monospace = definitions.families[&egui::FontFamily::Monospace].clone();
        let mut covered = vec![false; SAMPLES.len()];
        let font = font_data(
            crate::geodesic_presentation::TEX_GYRE_DEJAVU_MATH.to_vec(),
            0,
        )
        .expect("embedded math font");
        add_fallback(&mut definitions, font.clone(), &mut covered);
        let count = definitions.font_data.len();
        add_fallback(&mut definitions, font, &mut covered);
        assert_eq!(definitions.font_data.len(), count);
        assert!(definitions.families[&egui::FontFamily::Proportional].starts_with(&proportional));
        assert!(definitions.families[&egui::FontFamily::Monospace].starts_with(&monospace));
        assert_eq!(
            definitions.families[&egui::FontFamily::Proportional].len(),
            proportional.len() + 1,
        );
        assert_eq!(
            definitions.families[&egui::FontFamily::Monospace].len(),
            monospace.len() + 1,
        );
    }

    #[test]
    fn system_cjk_font_reaches_egui_when_available() {
        let Some(font) =
            fontconfig_font("sans-serif", Some('中')).filter(|font| has_character(font, '中'))
        else {
            return;
        };
        assert!(has_character(&font, '中'));
        let definitions = system_font_definitions();
        let context = egui::Context::default();
        context.set_fonts(definitions);
        let mut output = context.run_ui(egui::RawInput::default(), |context| {
            context.fonts_mut(|fonts| {
                for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                    let id = egui::FontId::new(16.0, family);
                    assert!(fonts.has_glyph(&id, '中'));
                    assert!(fonts.glyph_width(&id, '中') > 0.0);
                }
            });
        });
        output.textures_delta.clear();
    }

    #[test]
    fn installed_ttc_face_is_parsed_with_its_index_when_available() {
        let path = std::path::Path::new("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc");
        if !path.exists() {
            return;
        }
        let font = font_file(path, 1).expect("second TTC face");
        assert_eq!(font.index, 1);
        assert!(has_character(&font, '中'));
        assert!(font_file(path, u32::MAX).is_none());
        let mut definitions = egui::FontDefinitions::default();
        let mut covered = vec![false; SAMPLES.len()];
        file_fallbacks(
            &mut definitions,
            &mut covered,
            &["/not/a/geodesic/font", "/", path.to_str().expect("UTF-8")],
        );
        assert!(covered[0]);
        let fallback = definitions.families[&egui::FontFamily::Proportional]
            .last()
            .expect("fallback face");
        assert_eq!(definitions.font_data[fallback].index, 2);
    }
}
