//! Searchable, lazily loaded ETC center browser.

use std::sync::{Arc, Mutex, mpsc};

use crate::geodesic_core::{
    Extraversion, GeoCommand, GeometricObject, GeometrySnapshot, Label, real_affine_point,
};
use crate::geodesic_etc::{Center, CenterCatalog, CenterDetail};
use bevy::asset::io::Reader;
use bevy::asset::{Asset, AssetLoader, AssetServer, Assets, Handle, LoadContext};
use bevy::prelude::{Commands, Res, ResMut, Resource};
use bevy::reflect::TypePath;
use bevy_egui::egui;

use super::{glass, touch};
use crate::state::{ActiveTool, DocumentId, GuiState, TOUCH_TARGET, UiPlatform};

#[derive(Asset, Debug, TypePath)]
pub(crate) struct EtcArchiveAsset {
    pub(crate) bytes: Vec<u8>,
}

#[derive(Default, TypePath)]
pub(crate) struct EtcArchiveLoader;

impl AssetLoader for EtcArchiveLoader {
    type Asset = EtcArchiveAsset;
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
        Ok(EtcArchiveAsset { bytes })
    }

    fn extensions(&self) -> &[&str] {
        &["zip"]
    }
}

#[derive(Resource)]
pub(crate) struct EtcArchiveAssets {
    pub(crate) handle: Option<Handle<EtcArchiveAsset>>,
    installed: bool,
}

impl EtcArchiveAssets {
    pub(crate) fn loaded<'assets>(
        &self,
        assets: &'assets Assets<EtcArchiveAsset>,
    ) -> Option<&'assets EtcArchiveAsset> {
        self.handle.as_ref().and_then(|handle| assets.get(handle))
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy startup systems receive resources through ECS wrappers."
)]
pub(crate) fn initialize_assets(mut commands: Commands) {
    commands.insert_resource(EtcArchiveAssets {
        handle: None,
        installed: false,
    });
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy update systems receive resources through ECS wrappers."
)]
pub(crate) fn request_assets(
    mut archive_assets: ResMut<EtcArchiveAssets>,
    asset_server: Res<AssetServer>,
    state: Res<GuiState>,
) {
    if state.etc_browser.open && archive_assets.handle.is_none() {
        archive_assets.handle = Some(asset_server.load("etc_centers.zip"));
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy update systems receive resources through ECS wrappers."
)]
pub(crate) fn install_assets(
    mut archive_assets: ResMut<EtcArchiveAssets>,
    assets: Res<Assets<EtcArchiveAsset>>,
) {
    if archive_assets.installed {
        return;
    }
    let Some(archive) = archive_assets.loaded(&assets) else {
        return;
    };
    let _ = crate::geodesic_core::install_etc_catalog(
        crate::geodesic_etc::CenterCatalog::from_bytes(archive.bytes.clone()),
    );
    archive_assets.installed = true;
}

enum Request {
    Filter(String),
    Detail(u32),
}

enum Reply {
    Index(Result<Arc<Vec<Center>>, String>),
    Filter(String, Vec<usize>),
    Detail(u32, Result<(CenterDetail, Option<String>), String>),
}

struct Worker {
    requests: mpsc::Sender<Request>,
    replies: Mutex<mpsc::Receiver<Reply>>,
}

#[derive(Default)]
pub(crate) struct Browser {
    pub(crate) open: bool,
    worker: Option<Worker>,
    index: Option<Arc<Vec<Center>>>,
    filtered: Vec<usize>,
    query: String,
    selected: Option<u32>,
    mode: Extraversion,
    detail: Option<Result<(CenterDetail, Option<String>), String>>,
    error: Option<String>,
    document: Option<DocumentId>,
}

fn matches_query(center: &Center, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let id_query = query
        .strip_prefix("x(")
        .and_then(|value| value.strip_suffix(')'))
        .unwrap_or(query);
    center.id.to_string().contains(id_query) || center.name.to_lowercase().contains(query)
}

fn start_worker(context: egui::Context, bytes: Vec<u8>) -> Result<Worker, String> {
    let (requests, incoming) = mpsc::channel();
    let (outgoing, replies) = mpsc::channel();
    std::thread::Builder::new()
        .name("etc-browser".to_owned())
        .spawn(move || run_worker(&context, &incoming, &outgoing, bytes))
        .map_err(|error| format!("Could not start ETC browser: {error}"))?;
    Ok(Worker {
        requests,
        replies: Mutex::new(replies),
    })
}

fn run_worker(
    context: &egui::Context,
    incoming: &mpsc::Receiver<Request>,
    outgoing: &mpsc::Sender<Reply>,
    bytes: Vec<u8>,
) {
    let catalog = CenterCatalog::from_bytes(bytes);
    let centers = match catalog.centers() {
        Ok(centers) => Arc::new(centers),
        Err(error) => {
            let _ = outgoing.send(Reply::Index(Err(error.to_string())));
            context.request_repaint();
            return;
        }
    };
    let _ = outgoing.send(Reply::Index(Ok(Arc::clone(&centers))));
    context.request_repaint();
    while let Ok(request) = incoming.recv() {
        if outgoing
            .send(handle_request(&catalog, &centers, request))
            .is_err()
        {
            break;
        }
        context.request_repaint();
    }
}

fn handle_request(catalog: &CenterCatalog, centers: &[Center], request: Request) -> Reply {
    match request {
        Request::Filter(query) => {
            let normalized = query.trim().to_lowercase();
            let indices = centers
                .iter()
                .enumerate()
                .filter_map(|(index, center)| matches_query(center, &normalized).then_some(index))
                .collect();
            Reply::Filter(query, indices)
        }
        Request::Detail(id) => Reply::Detail(id, load_detail(catalog, id)),
    }
}

fn load_detail(catalog: &CenterCatalog, id: u32) -> Result<(CenterDetail, Option<String>), String> {
    let detail = catalog.detail(id).map_err(|error| error.to_string())?;
    let unsupported = detail.validate().err().map(|error| error.to_string());
    // Warm the core's separate catalog on this worker.
    if unsupported.is_none() {
        warm_core_catalog(id);
    }
    Ok((detail, unsupported))
}

fn warm_core_catalog(id: u32) {
    let mut construction = crate::geodesic_core::Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 1.0, 0.0), ("C", 0.0, 1.0)] {
        let Ok(label) = Label::parse(name) else {
            return;
        };
        if construction
            .apply(GeoCommand::AddPoint {
                label,
                point: crate::geodesic_core::ProjectivePoint::real_affine(x, y),
            })
            .is_err()
        {
            return;
        }
    }
    let (Ok(label), Ok(a), Ok(b), Ok(c)) = (
        Label::parse("I"),
        Label::parse("A"),
        Label::parse("B"),
        Label::parse("C"),
    ) else {
        return;
    };
    if let Ok(command) = make_command(id, label, &[a, b, c], Extraversion::Central) {
        let _ = construction.apply(command);
    }
}

fn make_command(
    id: u32,
    label: Label,
    vertices: &[Label],
    mode: Extraversion,
) -> Result<GeoCommand, String> {
    let [first, second, third] = vertices else {
        return Err("Choose three reference points.".to_owned());
    };
    if first == second || second == third || first == third {
        return Err("Reference points must be distinct.".to_owned());
    }
    Ok(GeoCommand::AddEtcCenterExtraversion {
        label,
        id,
        first: first.clone(),
        second: second.clone(),
        third: third.clone(),
        mode,
    })
}

fn result_rows(
    ui: &mut egui::Ui,
    row_height: f32,
    count: usize,
    contents: impl FnOnce(&mut egui::Ui, std::ops::Range<usize>),
) {
    egui::ScrollArea::vertical()
        .id_salt("etc_results")
        .max_height(200.0)
        .show_rows(ui, row_height, count, contents);
}

impl Browser {
    pub(crate) fn open_for(&mut self, document: DocumentId) {
        self.document = Some(document);
        self.open = true;
        self.mode = Extraversion::Central;
    }

    fn prepare(&mut self, context: &egui::Context, archive: Option<&EtcArchiveAsset>) {
        if self.worker.is_none() && self.error.is_none() {
            let Some(archive) = archive else {
                return;
            };
            match start_worker(context.clone(), archive.bytes.clone()) {
                Ok(worker) => self.worker = Some(worker),
                Err(error) => self.error = Some(error),
            }
        }
        self.receive();
    }

    fn request(&self, request: Request) {
        if let Some(worker) = &self.worker {
            let _ = worker.requests.send(request);
        }
    }

    fn receive(&mut self) {
        let replies: Vec<_> = self
            .worker
            .as_ref()
            .and_then(|worker| worker.replies.lock().ok())
            .map(|receiver| receiver.try_iter().collect())
            .unwrap_or_default();
        for reply in replies {
            match reply {
                Reply::Index(Ok(index)) => {
                    self.index = Some(index);
                    self.request(Request::Filter(self.query.clone()));
                }
                Reply::Index(Err(error)) => self.error = Some(error),
                Reply::Filter(query, indices) if query == self.query => self.filtered = indices,
                Reply::Detail(id, detail) if Some(id) == self.selected => {
                    self.detail = Some(detail);
                }
                Reply::Filter(..) | Reply::Detail(..) => {}
            }
        }
    }
}

pub(super) fn show(
    context: &egui::Context,
    state: &mut GuiState,
    platform: UiPlatform,
    archive: Option<&EtcArchiveAsset>,
) {
    if !state.etc_browser.open {
        return;
    }
    let mut browser = std::mem::take(&mut state.etc_browser);
    if browser.document != Some(state.workspace.active_id())
        || state.active_tool != ActiveTool::EtcCenter
    {
        if let Some(document) = browser
            .document
            .and_then(|id| state.workspace.document_mut(id))
        {
            document.tool_inputs.clear();
        }
        browser.open = false;
        state.etc_browser = browser;
        return;
    }
    browser.prepare(context, archive);
    show_window(context, &mut browser, state, platform);
    if !browser.open {
        state.tool_inputs.clear();
    }
    state.etc_browser = browser;
}

fn vertices_are_real(snapshot: &GeometrySnapshot, vertices: &[Label]) -> bool {
    vertices.iter().all(|label| {
        matches!(
            snapshot.object(label),
            Some(GeometricObject::Point(point)) if real_affine_point(point).is_ok(),
        )
    })
}

fn show_window(
    context: &egui::Context,
    browser: &mut Browser,
    state: &mut GuiState,
    platform: UiPlatform,
) {
    let mut open = true;
    let mut close = false;
    let id = egui::Id::new("etc_browser");
    let available = touch::available_rect(context, platform);
    let mut window = egui::Window::new(state.text("etc-centers"))
        .id(id)
        .frame(super::glass_window_frame(context))
        .default_pos(touch::window_default_pos(platform))
        .default_width(440.0_f32.min((available.width() - 24.0).max(100.0)))
        .collapsible(true)
        .constrain_to(available);
    if !platform.touch {
        window = window.open(&mut open);
    }
    glass::window_backdrop(context, id, window, |ui| {
        if platform.touch && ui.button(state.text("close")).clicked() {
            close = true;
        }
        let reserved_height = if platform.touch { 130.0 } else { 80.0 };
        egui::ScrollArea::vertical()
            .id_salt("etc_window_scroll")
            .max_height((available.height() - reserved_height).max(TOUCH_TARGET))
            .show(ui, |ui| {
                browser_contents(ui, browser, state, platform);
            });
    });
    browser.open = browser.open && open && !close;
}

fn browser_contents(
    ui: &mut egui::Ui,
    browser: &mut Browser,
    state: &mut GuiState,
    platform: UiPlatform,
) {
    let response = ui.add_sized(
        [ui.available_width(), touch::text_edit_min_size(platform).y],
        egui::TextEdit::singleline(&mut browser.query).hint_text(state.text("search-id-name")),
    );
    crate::soft_keyboard::focused_text_input(platform, &response, &browser.query);
    if response.changed() {
        browser.filtered.clear();
        browser.request(Request::Filter(browser.query.clone()));
    }
    if let Some(error) = &browser.error {
        ui.colored_label(ui.visuals().error_fg_color, error);
        return;
    }
    let Some(index) = &browser.index else {
        ui.label(state.text("loading-etc-index"));
        return;
    };
    let index = Arc::clone(index);
    show_results(ui, browser, &index, state, platform);
    let Some(id) = browser.selected else { return };
    if show_detail(ui, browser, &index, id, state) {
        construction_form(ui, browser, state, id);
    }
}

fn show_results(
    ui: &mut egui::Ui,
    browser: &mut Browser,
    index: &[Center],
    state: &GuiState,
    platform: UiPlatform,
) {
    ui.label(state.text_args(
        "centers-count",
        &[("count", browser.filtered.len().to_string())],
    ));
    let row_height = if platform.touch { TOUCH_TARGET } else { 24.0 };
    let mut selected = None;
    result_rows(ui, row_height, browser.filtered.len(), |ui, rows| {
        for row in rows {
            let center = &index[browser.filtered[row]];
            let label = format!("X({})  {}", center.id, center.name);
            if ui
                .add_sized(
                    [ui.available_width(), row_height],
                    egui::Button::new(&label)
                        .selected(browser.selected == Some(center.id))
                        .wrap_mode(egui::TextWrapMode::Truncate),
                )
                .on_hover_text(label)
                .clicked()
            {
                selected = Some(center.id);
            }
        }
    });
    if let Some(id) = selected {
        browser.selected = Some(id);
        browser.detail = None;
        browser.request(Request::Detail(id));
    }
}

fn show_detail(
    ui: &mut egui::Ui,
    browser: &Browser,
    index: &[Center],
    id: u32,
    state: &GuiState,
) -> bool {
    ui.separator();
    if let Ok(position) = index.binary_search_by_key(&id, |center| center.id) {
        let center = &index[position];
        ui.heading(format!("X({id}) {}", center.name));
    }
    match &browser.detail {
        None => {
            ui.label(state.text("loading-center-details"));
            return false;
        }
        Some(Err(error)) => {
            ui.colored_label(
                ui.visuals().error_fg_color,
                state.text_args("details-unavailable", &[("error", error.clone())]),
            );
            return false;
        }
        Some(Ok((detail, unsupported))) => {
            ui.label(state.text_args("coordinates", &[("kind", detail.kind.as_str().to_owned())]));
            ui.label(&detail.coordinates);
            if let Some(description) = &detail.description {
                ui.label(description);
            }
            if let Some(error) = unsupported {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    state.text_args("unsupported-formula", &[("error", error.clone())]),
                );
                return false;
            }
        }
    }
    true
}

fn construction_form(ui: &mut egui::Ui, browser: &mut Browser, state: &mut GuiState, id: u32) {
    ui.horizontal_wrapped(|ui| {
        for (mode, label) in [
            (Extraversion::Central, state.text("ordinary")),
            (Extraversion::A, "A".to_owned()),
            (Extraversion::B, "B".to_owned()),
            (Extraversion::C, "C".to_owned()),
        ] {
            ui.selectable_value(&mut browser.mode, mode, label);
        }
    });
    let validation = center_command(state, id, browser.mode);
    if let Err(error) = &validation {
        ui.label(error);
    }
    if ui
        .add_enabled(
            validation.is_ok() && state.project_is_editable(),
            egui::Button::new(state.text("create")),
        )
        .clicked()
        && let Ok((label, command)) = validation
    {
        match commit_center(state, &label, command) {
            Ok(()) => {
                browser.open = false;
            }
            Err(error) => {
                state.set_error(state.text_args("error-prefix", &[("error", error)]));
            }
        }
    }
}

fn center_command(
    state: &GuiState,
    id: u32,
    mode: Extraversion,
) -> Result<(Label, GeoCommand), String> {
    let label = crate::canvas::next_tool_label(&state.project.construction, ActiveTool::EtcCenter)
        .ok_or_else(|| "Unable to create an object label.".to_owned())?;
    let command = make_command(id, label.clone(), &state.tool_inputs, mode)?;
    if state
        .project
        .construction
        .evaluate()
        .is_ok_and(|snapshot| vertices_are_real(&snapshot, &state.tool_inputs))
    {
        Ok((label, command))
    } else {
        Err("Choose existing real finite points.".to_owned())
    }
}

fn commit_center(state: &mut GuiState, label: &Label, command: GeoCommand) -> Result<(), String> {
    state
        .project
        .construction
        .apply(command)
        .map_err(|error| error.to_string())?;
    state.select_only(label.clone());
    state.tool_inputs.clear();
    state.set_info(state.text_args("created-etc-center", &[("label", label.to_string())]));
    state.sync_lisp_draft();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_id_and_case_insensitive_name() {
        let center = Center {
            id: 123,
            name: "Example Center".to_owned(),
        };
        for query in ["", "23", "X(123)", "example", "CENTER"] {
            assert!(matches_query(&center, &query.to_lowercase()), "{query}");
        }
        assert!(!matches_query(&center, "124"));
    }

    #[test]
    fn command_preserves_order_and_rejects_invalid_input() {
        let a = Label::parse("A").expect("label");
        let b = Label::parse("B").expect("label");
        let c = Label::parse("C").expect("label");
        let vertices = [c.clone(), a.clone(), b.clone()];
        assert!(
            matches!(make_command(7, Label::parse("P").expect("label"), &vertices, Extraversion::A), Ok(GeoCommand::AddEtcCenterExtraversion { id: 7, first, second, third, mode: Extraversion::A, .. }) if first == c && second == a && third == b),
        );
        let output = Label::parse("P").expect("label");
        assert!(
            make_command(7, output.clone(), &[a.clone(), a, b], Extraversion::Central).is_err(),
        );
        assert!(make_command(7, output, &[], Extraversion::Central).is_err());
    }

    #[test]
    fn tool_collects_ordered_distinct_points_and_creates_a_dynamic_center() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 8 (point A 0 0) (point B 4 0) (point C 0 3) (point point_1 9 9))",
            )
            .expect("project"),
        );
        state.select_tool(ActiveTool::EtcCenter);
        let infinity = Label::parse("infinity").expect("label");
        state
            .project
            .construction
            .apply(GeoCommand::AddPoint {
                label: infinity.clone(),
                point: crate::geodesic_core::ProjectivePoint::new(
                    1.0.into(),
                    0.0.into(),
                    0.0.into(),
                )
                .expect("point"),
            })
            .expect("add infinity");
        crate::canvas::apply_tool_label(&mut state, infinity, false);
        assert_eq!(state.tool_inputs, []);
        for name in ["C", "A", "C", "B"] {
            crate::canvas::apply_tool_label(&mut state, Label::parse(name).expect("label"), false);
        }
        assert!(state.etc_browser.open);
        assert_eq!(
            state
                .tool_inputs
                .iter()
                .map(Label::as_str)
                .collect::<Vec<_>>(),
            ["C", "A", "B"],
        );
        let (label, command) = center_command(&state, 1, Extraversion::A).expect("command");
        assert_eq!(label.as_str(), "point_2");
        assert!(matches!(
            &command,
            GeoCommand::AddEtcCenterExtraversion { first, second, third, mode: Extraversion::A, .. }
                if first.as_str() == "C" && second.as_str() == "A" && third.as_str() == "B"
        ));
        commit_center(&mut state, &label, command).expect("create center");
        assert_dynamic_center(&mut state, &label);
    }

    fn assert_dynamic_center(state: &mut GuiState, label: &Label) {
        let before = state.project.construction.evaluate().expect("snapshot");
        let Some(GeometricObject::Point(before)) = before.object(label) else {
            panic!("center must be defined");
        };
        state
            .project
            .construction
            .apply(GeoCommand::MovePoint {
                label: Label::parse("B").expect("label"),
                point: crate::geodesic_core::ProjectivePoint::real_affine(8.0, 0.0),
            })
            .expect("move");
        let after = state.project.construction.evaluate().expect("snapshot");
        let Some(GeometricObject::Point(after)) = after.object(label) else {
            panic!("center must remain defined");
        };
        assert!(!before.is_equivalent_to(after));
        state.project.construction.undo().expect("undo move");
        state.project.construction.undo().expect("undo center");
        assert!(!state.project.construction.contains_label(label));
        state.project.construction.redo().expect("redo center");
        assert!(state.project.construction.contains_label(label));
    }

    #[test]
    fn browser_does_not_transfer_pending_vertices_to_another_document() {
        let mut state = GuiState::default();
        let original = state.workspace.active_id();
        state.select_tool(ActiveTool::EtcCenter);
        state.tool_inputs = ["A", "B", "C"]
            .into_iter()
            .map(Label::parse)
            .map(|label| label.expect("label"))
            .collect();
        state.etc_browser.open_for(original);
        state.workspace.new_untitled();
        show(
            &egui::Context::default(),
            &mut state,
            UiPlatform { touch: false },
            None,
        );
        assert!(!state.etc_browser.open);
        assert_eq!(state.tool_inputs, []);
        assert_eq!(
            state
                .workspace
                .document(original)
                .expect("document")
                .tool_inputs,
            [],
        );
    }

    #[test]
    fn result_list_only_visits_visible_rows() {
        let context = egui::Context::default();
        let mut range = 0..0;
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            result_rows(ui, 36.0, 67_000, |_, rows| range = rows);
        });
        output.textures_delta.clear();
        assert_eq!(range.start, 0);
        assert!(range.end > 0 && range.end < 30, "{range:?}");
    }

    fn browser_with_long_details() -> Browser {
        Browser {
            open: true,
            index: Some(Arc::new(vec![Center {
                id: 1,
                name: "A very long triangle center name that should wrap".to_owned(),
            }])),
            filtered: vec![0],
            selected: Some(1),
            detail: Some(Ok((
                CenterDetail {
                    kind: crate::geodesic_etc::CenterKind::Barycentric,
                    coordinates: "a+b+c+".repeat(80),
                    description: Some("A long description. ".repeat(20)),
                },
                None,
            ))),
            ..Browser::default()
        }
    }

    #[test]
    fn touch_window_fits_compact_viewports_with_long_details() {
        for size in [egui::vec2(320.0, 480.0), egui::vec2(320.0, 220.0)] {
            let context = egui::Context::default();
            let platform = UiPlatform { touch: true };
            touch::apply_touch_style(&context, platform);
            let mut state = GuiState::default();
            let mut browser = browser_with_long_details();
            let mut close_visible = false;
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                let mut output = context.run_ui(input, |ui| {
                    show_window(ui.ctx(), &mut browser, &mut state, platform);
                });
                close_visible = output.shapes.iter().any(|shape| {
                    matches!(
                        &shape.shape,
                        egui::Shape::Text(text)
                            if text.galley.job.text == "Close"
                                && shape.clip_rect.contains(text.visual_bounding_rect().center()),
                    )
                });
                output.textures_delta.clear();
            }
            let rect = context
                .memory(|memory| memory.area_rect(egui::Id::new("etc_browser")))
                .expect("window rect");
            assert!(
                rect.width() <= size.x && rect.height() <= size.y,
                "{size:?}: {rect:?}",
            );
            assert!(
                rect.left() >= 0.0
                    && rect.top() >= 0.0
                    && rect.right() <= size.x
                    && rect.bottom() <= size.y,
                "{size:?}: {rect:?}",
            );
            assert!(close_visible, "Close button is clipped at {size:?}");
        }
    }
}
