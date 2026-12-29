use bevy::asset::io::Reader;
use bevy::asset::{Asset, AssetLoader, AssetServer, Assets, LoadContext};
use bevy::prelude::{Commands, Handle, Res, ResMut, Resource};
use bevy::reflect::TypePath;
use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use unic_langid::{LanguageIdentifier, langid};

#[derive(Asset, Debug, TypePath)]
pub(crate) struct FluentText {
    pub(crate) source: String,
}

#[derive(Default, TypePath)]
pub(crate) struct FluentTextLoader;

impl AssetLoader for FluentTextLoader {
    type Asset = FluentText;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        _load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let source = String::from_utf8(bytes)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        Ok(FluentText { source })
    }

    fn extensions(&self) -> &[&str] {
        &["ftl"]
    }
}

#[derive(Resource)]
pub(crate) struct LocalizationAssets {
    locale: LanguageIdentifier,
    english: Handle<FluentText>,
    chinese: Handle<FluentText>,
    installed: bool,
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy startup systems receive resources through ECS wrappers."
)]
pub(crate) fn request_assets(mut commands: Commands, asset_server: Res<AssetServer>) {
    let requested = std::env::var("GEODESIC_LOCALE")
        .ok()
        .or_else(sys_locale::get_locale)
        .unwrap_or_else(|| "en-US".to_owned());
    commands.insert_resource(LocalizationAssets {
        locale: locale_for(&requested),
        english: asset_server.load("locales/en-US/main.ftl"),
        chinese: asset_server.load("locales/zh-CN/main.ftl"),
        installed: false,
    });
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy update systems receive resources through ECS wrappers."
)]
pub(crate) fn install_assets(
    mut localization_assets: ResMut<LocalizationAssets>,
    assets: Res<Assets<FluentText>>,
    mut state: ResMut<crate::state::GuiState>,
) {
    if localization_assets.installed {
        return;
    }
    let (Some(english), Some(chinese)) = (
        assets.get(&localization_assets.english),
        assets.get(&localization_assets.chinese),
    ) else {
        return;
    };
    state.localization = Localization::from_sources(
        localization_assets.locale.clone(),
        &english.source,
        &chinese.source,
    );
    localization_assets.installed = true;
}

/// Fluent messages selected from the system locale.
pub(crate) struct Localization {
    bundle: FluentBundle<FluentResource>,
}

impl Localization {
    pub(crate) fn new() -> Self {
        let requested = std::env::var("GEODESIC_LOCALE").unwrap_or_else(|_| "en-US".to_owned());
        let locale = locale_for(&requested);
        if let Some((english, chinese)) = load_external_sources() {
            Self::from_sources(locale, &english, &chinese)
        } else {
            Self::empty(locale)
        }
    }

    fn empty(locale: LanguageIdentifier) -> Self {
        let mut bundle = FluentBundle::new_concurrent(vec![locale]);
        // Preserve the plain status-message contract used by the GUI and its
        // tests; dynamic values are already rendered as user-facing strings.
        bundle.set_use_isolating(false);
        Self { bundle }
    }

    fn from_sources(locale: LanguageIdentifier, english: &str, chinese: &str) -> Self {
        let source = if locale == langid!("zh-CN") {
            chinese
        } else {
            english
        };
        let mut localization = Self::empty(locale);
        if let Ok(resource) = FluentResource::try_new(source.to_owned()) {
            let _ = localization.bundle.add_resource(resource);
        }
        localization
    }

    pub(crate) fn text(&self, id: &str) -> String {
        self.text_args(id, &[])
    }

    pub(crate) fn text_args(&self, id: &str, values: &[(&str, String)]) -> String {
        let Some(message) = self.bundle.get_message(id) else {
            return id.to_owned();
        };
        let Some(pattern) = message.value() else {
            return id.to_owned();
        };
        let mut args = FluentArgs::new();
        for (name, value) in values {
            args.set(*name, value.clone());
        }
        let mut errors = Vec::new();
        self.bundle
            .format_pattern(pattern, Some(&args), &mut errors)
            .into_owned()
    }

    pub(crate) fn tool_name(&self, tool: crate::tool::ActiveTool) -> String {
        self.text(tool_name_id(tool))
    }

    pub(crate) fn tool_documentation(&self, tool: crate::tool::ActiveTool) -> String {
        self.text(tool_documentation_id(tool))
    }

    pub(crate) fn tool_hint(
        &self,
        tool: crate::tool::ActiveTool,
        step: usize,
        similarity: crate::state::SimilaritySourceChoice,
        fallback: &str,
    ) -> String {
        let id = tool_hint_id(tool, step, similarity);
        let text = self.text(id);
        if text == id {
            fallback.to_owned()
        } else {
            text
        }
    }
}

fn locale_for(requested: &str) -> LanguageIdentifier {
    let normalized = requested.to_ascii_lowercase().replace('_', "-");
    if normalized.starts_with("zh") {
        langid!("zh-CN")
    } else {
        langid!("en-US")
    }
}

fn load_external_sources() -> Option<(String, String)> {
    ["assets", "../../assets"].into_iter().find_map(|root| {
        let english = std::fs::read_to_string(format!("{root}/locales/en-US/main.ftl")).ok()?;
        let chinese = std::fs::read_to_string(format!("{root}/locales/zh-CN/main.ftl")).ok()?;
        Some((english, chinese))
    })
}

fn tool_name_id(tool: crate::tool::ActiveTool) -> &'static str {
    use crate::tool::ActiveTool;
    match tool {
        ActiveTool::Move => "tool-name-move",
        ActiveTool::Point => "tool-name-point",
        ActiveTool::PointOnLocus => "tool-name-point-on-object",
        ActiveTool::EtcCenter => "tool-name-etc-center",
        ActiveTool::Line => "tool-name-line",
        ActiveTool::Intersection => "tool-name-intersect",
        ActiveTool::Tangent => "tool-name-tangent",
        ActiveTool::Polar => "tool-name-polar",
        ActiveTool::Segment => "tool-name-segment",
        ActiveTool::Ray => "tool-name-ray",
        ActiveTool::Vector => "tool-name-vector",
        ActiveTool::Parallel => "tool-name-parallel",
        ActiveTool::Perpendicular => "tool-name-perpendicular",
        ActiveTool::PerpendicularFoot => "tool-name-perpendicular-foot",
        ActiveTool::Midpoint => "tool-name-midpoint",
        ActiveTool::PerpendicularBisector => "tool-name-perpendicular-bisector",
        ActiveTool::AngleBisector => "tool-name-angle-bisector",
        ActiveTool::CircleCenterPoint => "tool-name-circle",
        ActiveTool::CircleDiameter => "tool-name-circle-diameter",
        ActiveTool::CircleThreePoints => "tool-name-circle-three-points",
        ActiveTool::ConicFivePoints => "tool-name-conic-five-points",
        ActiveTool::Ellipse => "tool-name-ellipse",
        ActiveTool::Hyperbola => "tool-name-hyperbola",
        ActiveTool::Parabola => "tool-name-parabola",
        ActiveTool::CircularArc => "tool-name-circular-arc",
        ActiveTool::CircularSector => "tool-name-circular-sector",
        ActiveTool::Semicircle => "tool-name-semicircle",
        ActiveTool::FilledPolygon => "tool-name-polygon",
        ActiveTool::RegularPolygon => "tool-name-regular-polygon",
        ActiveTool::ReflectLine => "tool-name-reflect-line",
        ActiveTool::ReflectPoint => "tool-name-reflect-point",
        ActiveTool::Translate => "tool-name-translate",
        ActiveTool::Rotate => "tool-name-rotate",
        ActiveTool::Dilate => "tool-name-dilate",
        ActiveTool::Mark => "tool-name-mark",
        ActiveTool::Visibility => "tool-name-show-hide",
    }
}

fn tool_documentation_id(tool: crate::tool::ActiveTool) -> &'static str {
    use crate::tool::ActiveTool;
    match tool {
        ActiveTool::Move => "tool-doc-move",
        ActiveTool::Point => "tool-doc-point",
        ActiveTool::PointOnLocus => "tool-doc-point-on-object",
        ActiveTool::EtcCenter => "tool-doc-etc-center",
        ActiveTool::Line => "tool-doc-line",
        ActiveTool::Intersection => "tool-doc-intersect",
        ActiveTool::Tangent => "tool-doc-tangent",
        ActiveTool::Polar => "tool-doc-polar",
        ActiveTool::Segment => "tool-doc-segment",
        ActiveTool::Ray => "tool-doc-ray",
        ActiveTool::Vector => "tool-doc-vector",
        ActiveTool::Parallel => "tool-doc-parallel",
        ActiveTool::Perpendicular => "tool-doc-perpendicular",
        ActiveTool::PerpendicularFoot => "tool-doc-perpendicular-foot",
        ActiveTool::Midpoint => "tool-doc-midpoint",
        ActiveTool::PerpendicularBisector => "tool-doc-perpendicular-bisector",
        ActiveTool::AngleBisector => "tool-doc-angle-bisector",
        ActiveTool::CircleCenterPoint => "tool-doc-circle",
        ActiveTool::CircleDiameter => "tool-doc-circle-diameter",
        ActiveTool::CircleThreePoints => "tool-doc-circle-three-points",
        ActiveTool::ConicFivePoints => "tool-doc-conic-five-points",
        ActiveTool::Ellipse => "tool-doc-ellipse",
        ActiveTool::Hyperbola => "tool-doc-hyperbola",
        ActiveTool::Parabola => "tool-doc-parabola",
        ActiveTool::CircularArc => "tool-doc-circular-arc",
        ActiveTool::CircularSector => "tool-doc-circular-sector",
        ActiveTool::Semicircle => "tool-doc-semicircle",
        ActiveTool::FilledPolygon => "tool-doc-polygon",
        ActiveTool::RegularPolygon => "tool-doc-regular-polygon",
        ActiveTool::ReflectLine => "tool-doc-reflect-line",
        ActiveTool::ReflectPoint => "tool-doc-reflect-point",
        ActiveTool::Translate => "tool-doc-translate",
        ActiveTool::Rotate => "tool-doc-rotate",
        ActiveTool::Dilate => "tool-doc-dilate",
        ActiveTool::Mark => "tool-doc-mark",
        ActiveTool::Visibility => "tool-doc-show-hide",
    }
}

fn tool_hint_id(
    tool: crate::tool::ActiveTool,
    step: usize,
    similarity: crate::state::SimilaritySourceChoice,
) -> &'static str {
    use crate::tool::ActiveTool;
    match tool {
        ActiveTool::Move
        | ActiveTool::Point
        | ActiveTool::PointOnLocus
        | ActiveTool::EtcCenter
        | ActiveTool::Line
        | ActiveTool::PerpendicularBisector
        | ActiveTool::Intersection
        | ActiveTool::Tangent
        | ActiveTool::Polar
        | ActiveTool::Segment
        | ActiveTool::Vector
        | ActiveTool::Ray
        | ActiveTool::Parallel
        | ActiveTool::Perpendicular
        | ActiveTool::PerpendicularFoot
        | ActiveTool::Midpoint
        | ActiveTool::AngleBisector => basic_hint_id(tool, step),
        ActiveTool::CircleCenterPoint
        | ActiveTool::CircleDiameter
        | ActiveTool::CircleThreePoints
        | ActiveTool::ConicFivePoints
        | ActiveTool::Ellipse
        | ActiveTool::Hyperbola
        | ActiveTool::Parabola => conic_hint_id(tool, step),
        ActiveTool::CircularArc
        | ActiveTool::CircularSector
        | ActiveTool::Semicircle
        | ActiveTool::FilledPolygon
        | ActiveTool::RegularPolygon
        | ActiveTool::ReflectLine
        | ActiveTool::ReflectPoint => shape_hint_id(tool, step),
        ActiveTool::Translate
        | ActiveTool::Rotate
        | ActiveTool::Dilate
        | ActiveTool::Mark
        | ActiveTool::Visibility => transform_hint_id(tool, step, similarity),
    }
}

fn basic_hint_id(tool: crate::tool::ActiveTool, step: usize) -> &'static str {
    use crate::tool::ActiveTool;
    match tool {
        ActiveTool::Move => "hint-move",
        ActiveTool::Point => "hint-point",
        ActiveTool::PointOnLocus => "hint-point-on-object",
        ActiveTool::EtcCenter => indexed_id("hint-select-vertex", step),
        ActiveTool::Line | ActiveTool::PerpendicularBisector => {
            indexed_id("hint-select-point", step)
        }
        ActiveTool::Intersection => indexed_id("hint-select-object", step),
        ActiveTool::Tangent => first_second("hint-tangent-first", "hint-tangent-second", step),
        ActiveTool::Polar => first_second("hint-polar-first", "hint-polar-second", step),
        ActiveTool::Segment | ActiveTool::Vector => {
            first_second("hint-start-point", "hint-end-point", step)
        }
        ActiveTool::Ray => first_second("hint-ray-origin", "hint-ray-through", step),
        ActiveTool::Parallel | ActiveTool::Perpendicular | ActiveTool::PerpendicularFoot => {
            first_second("hint-select-point-only", "hint-select-line", step)
        }
        ActiveTool::Midpoint => {
            first_second("hint-midpoint-first", "hint-select-second-point", step)
        }
        ActiveTool::AngleBisector => indexed_id("hint-angle-bisector", step),
        _ => unreachable!("non-basic tool routed to basic_hint_id"),
    }
}

fn conic_hint_id(tool: crate::tool::ActiveTool, step: usize) -> &'static str {
    use crate::tool::ActiveTool;
    match tool {
        ActiveTool::CircleCenterPoint => {
            first_second("hint-select-center", "hint-circle-point", step)
        }
        ActiveTool::CircleDiameter => {
            first_second("hint-diameter-first", "hint-diameter-second", step)
        }
        ActiveTool::CircleThreePoints => indexed_id("hint-select-point", step),
        ActiveTool::ConicFivePoints => indexed_id("hint-conic-five", step),
        ActiveTool::Ellipse => [
            "hint-first-focus",
            "hint-second-focus",
            "hint-ellipse-point",
        ][step.min(2)],
        ActiveTool::Hyperbola => [
            "hint-first-focus",
            "hint-second-focus",
            "hint-hyperbola-point",
        ][step.min(2)],
        ActiveTool::Parabola => first_second("hint-focus", "hint-directrix", step),
        _ => unreachable!("non-conic tool routed to conic_hint_id"),
    }
}

fn shape_hint_id(tool: crate::tool::ActiveTool, step: usize) -> &'static str {
    use crate::tool::ActiveTool;
    match tool {
        ActiveTool::CircularArc | ActiveTool::CircularSector => {
            ["hint-select-center", "hint-start-point", "hint-end-point"][step.min(2)]
        }
        ActiveTool::Semicircle => first_second("hint-first-endpoint", "hint-second-endpoint", step),
        ActiveTool::FilledPolygon => "hint-polygon",
        ActiveTool::RegularPolygon => first_second("hint-first-vertex", "hint-second-vertex", step),
        ActiveTool::ReflectLine => first_second("hint-reflect-object", "hint-mirror-line", step),
        ActiveTool::ReflectPoint => first_second("hint-reflect-object", "hint-center-point", step),
        _ => unreachable!("non-shape tool routed to shape_hint_id"),
    }
}

fn transform_hint_id(
    tool: crate::tool::ActiveTool,
    step: usize,
    similarity: crate::state::SimilaritySourceChoice,
) -> &'static str {
    use crate::state::SimilaritySourceChoice;
    use crate::tool::ActiveTool;
    match tool {
        ActiveTool::Translate => [
            "hint-translate-object",
            "hint-translation-start",
            "hint-translation-end",
        ][step.min(2)],
        ActiveTool::Rotate => match similarity {
            SimilaritySourceChoice::CenterPair => [
                "hint-rotate-object",
                "hint-rotation-center",
                "hint-source-point",
                "hint-image-point",
            ][step.min(3)],
            SimilaritySourceChoice::TwoPairs => [
                "hint-rotate-object",
                "hint-first-source-point",
                "hint-image-point",
                "hint-second-source-point",
                "hint-image-point",
            ][step.min(4)],
        },
        ActiveTool::Dilate => [
            "hint-dilate-object",
            "hint-dilation-center",
            "hint-source-point",
            "hint-image-point",
        ][step.min(3)],
        ActiveTool::Mark => "hint-mark",
        ActiveTool::Visibility => "hint-visibility",
        _ => unreachable!("non-transform tool routed to transform_hint_id"),
    }
}

fn first_second(first: &'static str, second: &'static str, step: usize) -> &'static str {
    if step == 0 { first } else { second }
}

fn indexed_id(prefix: &'static str, step: usize) -> &'static str {
    match (prefix, step) {
        ("hint-select-vertex", 0) => "hint-vertex-a",
        ("hint-select-vertex", 1) => "hint-vertex-b",
        ("hint-select-vertex", _) => "hint-vertex-c",
        ("hint-select-point" | "hint-angle-bisector", 0) => "hint-first-point",
        ("hint-select-point", 1) => "hint-second-point",
        ("hint-select-point", _) => "hint-third-point",
        ("hint-select-object", 0) => "hint-first-object",
        ("hint-select-object", _) => "hint-second-object",
        ("hint-angle-bisector", 1) => "hint-vertex",
        ("hint-angle-bisector", _) => "hint-second-point",
        ("hint-conic-five", 0) => "hint-conic-first",
        ("hint-conic-five", 1) => "hint-conic-second",
        ("hint-conic-five", 2) => "hint-conic-third",
        ("hint-conic-five", 3) => "hint-conic-fourth",
        ("hint-conic-five", _) => "hint-conic-fifth",
        _ => prefix,
    }
}

#[cfg(test)]
mod tests {
    use super::{Localization, locale_for};

    #[test]
    fn locale_selection_accepts_common_chinese_variants() {
        assert_eq!(locale_for("zh_CN"), unic_langid::langid!("zh-CN"));
        assert_eq!(locale_for("zh-Hans"), unic_langid::langid!("zh-CN"));
        assert_eq!(locale_for("en_GB"), unic_langid::langid!("en-US"));
    }

    #[test]
    fn external_messages_format_in_both_supported_locales() {
        let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let english_source = std::fs::read_to_string(assets.join("locales/en-US/main.ftl"))
            .unwrap_or_else(|error| panic!("English resource: {error}"));
        let chinese_source = std::fs::read_to_string(assets.join("locales/zh-CN/main.ftl"))
            .unwrap_or_else(|error| panic!("Chinese resource: {error}"));
        let english = Localization::from_sources(
            unic_langid::langid!("en-US"),
            &english_source,
            &chinese_source,
        );
        assert_eq!(english.text("app-name"), "Geodesic");
        let chinese = Localization::from_sources(
            unic_langid::langid!("zh-CN"),
            &english_source,
            &chinese_source,
        );
        assert_eq!(chinese.text("app-name"), "Geodesic");
    }
}
