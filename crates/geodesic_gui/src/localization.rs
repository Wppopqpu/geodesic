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
        self.text(tool.name_id())
    }

    pub(crate) fn tool_documentation(&self, tool: crate::tool::ActiveTool) -> String {
        self.text(tool.documentation_id())
    }

    pub(crate) fn tool_hint(
        &self,
        tool: crate::tool::ActiveTool,
        step: usize,
        similarity: crate::state::SimilaritySourceChoice,
        fallback: &str,
    ) -> String {
        let id = tool.hint_id(step, similarity);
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

    #[test]
    fn gui_message_keys_exist_in_both_locale_resources() {
        let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let english_source = std::fs::read_to_string(assets.join("locales/en-US/main.ftl"))
            .unwrap_or_else(|error| panic!("English resource: {error}"));
        let chinese_source = std::fs::read_to_string(assets.join("locales/zh-CN/main.ftl"))
            .unwrap_or_else(|error| panic!("Chinese resource: {error}"));
        let keys = [
            "error-unable-evaluate",
            "error-unable-create-label",
            "error-unable-create-labels",
            "error-point-on-locus-unsupported",
            "error-intersection-undefined",
            "error-intersection-no-branch",
            "error-intersection-no-remaining-branch",
            "error-tangent-input",
            "error-tangent-requires",
            "error-not-intersectable",
            "error-mark-not-incident",
            "error-mark-not-tangent",
            "error-mark-no-object",
            "mark-cleared",
            "mark-recorded",
            "mark-select",
            "mark-select-point",
            "mark-select-trajectory",
            "mark-select-one-each",
            "mark-implied",
            "mark-recorded-pair",
            "mark-tangent-implied",
            "mark-tangent-recorded",
            "created-object",
            "created-objects",
            "selected-object",
            "selected-intersection",
            "selected-tangent-point",
            "point-already-exists",
            "select-from-canvas",
            "select-second-point",
            "select-another-vertex",
            "select-new-vertex",
            "select-different-vertex",
            "select-intersection-object",
            "select-second-object",
            "selection-cleared",
            "object-kind-intersection",
            "object-kind-tangent",
            "object-kind-center",
            "all-intersections-exist",
            "no-intersection-exists",
            "all-tangents-exist",
            "all-common-tangents-exist",
            "enter-vertex-count",
            "choose-polarity-mode",
            "caption-latex-placeholder",
            "hidden-no-real-affine",
            "hidden-no-real-points",
            "hidden-at-infinity",
            "hidden-degenerate-conic",
            "hidden-numerically-uncertain",
            "restored-workspace",
            "discarded-recovery-copy",
            "recovery-discard-failed",
            "recovery-copy-retained",
            "recovery-write-blocked",
        ];
        for locale in [
            Localization::from_sources(
                unic_langid::langid!("en-US"),
                &english_source,
                &chinese_source,
            ),
            Localization::from_sources(
                unic_langid::langid!("zh-CN"),
                &english_source,
                &chinese_source,
            ),
        ] {
            for key in keys {
                assert_ne!(locale.text(key), key, "missing localization key: {key}");
            }
        }
    }
}
