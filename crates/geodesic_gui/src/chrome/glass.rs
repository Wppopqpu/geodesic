//! Frosted-glass painting for the egui chrome.
//!
//! Every chrome surface samples the blurred canvas backdrop that the Bevy
//! render pipeline writes each time the canvas changes. A surface paints a
//! rounded mesh whose UVs follow its position over the window, then draws its
//! contents on top; the mesh's vertex tint is the surface opacity, so floating
//! windows stay clearer than text-heavy sidebars.
//!
//! The backdrop texture ids reach this module through egui's temporary data,
//! published once per chrome pass by [`publish`]. Without a render world, as in
//! plain egui tests, surfaces fall back to their opaque color.

use bevy_egui::egui;

/// egui temporary-data key of this frame's backdrop textures.
const BACKDROP_KEY: &str = "geodesic_glass_backdrop";
/// Shared order for interactive floating windows and popup menus.
///
/// Keeping these surfaces in one reorderable order lets egui raise whichever
/// surface was clicked last, while the view controls remain below them.
pub(super) const FLOATING_ORDER: egui::Order = egui::Order::Foreground;
/// Order of the canvas view controls, below every interactive floating surface.
pub(super) const VIEW_CONTROLS_ORDER: egui::Order = egui::Order::Middle;

/// Segments per rounded corner of a glass mesh.
const CORNER_SEGMENTS: usize = 6;
/// Width of the antialiased edge fade, in points.
const EDGE_FEATHER: f32 = 1.0;

/// Render textures the chrome samples.
#[derive(Clone, Copy, Default)]
pub(crate) struct GlassTextures {
    /// The sharp offscreen canvas.
    pub(crate) canvas: Option<egui::TextureId>,
    /// The blurred canvas backdrop.
    pub(crate) backdrop: Option<egui::TextureId>,
}

/// Publishes this frame's textures for the chrome helpers.
pub(crate) fn publish(context: &egui::Context, textures: GlassTextures) {
    context.data_mut(|data| data.insert_temp(egui::Id::new(BACKDROP_KEY), textures));
}

fn textures(context: &egui::Context) -> GlassTextures {
    context
        .data(|data| data.get_temp(egui::Id::new(BACKDROP_KEY)))
        .unwrap_or_default()
}

/// Paints the sharp canvas image across the viewport.
///
/// It is the bottom layer of the chrome pass: panels, windows, and menus are
/// drawn over it, and every glass surface samples the blurred sibling.
pub(crate) fn paint_canvas(painter: &egui::Painter, viewport: egui::Rect) {
    let Some(canvas) = textures(painter.ctx()).canvas else {
        return;
    };
    painter.image(
        canvas,
        viewport,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

/// One kind of chrome surface, deciding how opaque its tint is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GlassSurface {
    /// Floating tool windows: the most transparent surface.
    Window,
    /// Dropdown and context menus.
    Menu,
    /// The command completion popup.
    Popup,
    /// Docked command and message bars.
    Bar,
    /// Text-heavy side panels.
    Sidebar,
    /// The construction toolbar.
    Toolbar,
    /// The document tab strip.
    Tabs,
    /// The active document tab.
    ActiveTab,
    /// An inactive document tab.
    InactiveTab,
    /// The full-window modal backdrop.
    Modal,
}

impl GlassSurface {
    /// Tint alpha over the blurred canvas.
    ///
    /// Floating windows are the most transparent; text-heavy docked surfaces
    /// stay readable over busy geometry.
    pub(crate) const fn opacity(self) -> u8 {
        match self {
            Self::Window => 180,
            Self::Menu => 214,
            Self::Popup => 218,
            Self::Bar => 234,
            Self::Sidebar | Self::Toolbar => 242,
            Self::Tabs => 236,
            Self::ActiveTab => 246,
            Self::InactiveTab => 230,
            Self::Modal => 120,
        }
    }

    /// Opaque surface color under the blur.
    pub(crate) fn base_color(self, visuals: &egui::Visuals) -> egui::Color32 {
        match self {
            Self::Modal => egui::Color32::BLACK,
            Self::Window | Self::Menu | Self::Popup => visuals.window_fill(),
            Self::Tabs => super::tabs::tab_strip_fill(visuals),
            Self::ActiveTab => super::tabs::tab_fill(visuals, true),
            Self::InactiveTab => super::tabs::tab_fill(visuals, false),
            _ => visuals.panel_fill,
        }
    }

    /// Tint multiplied over the blurred backdrop.
    pub(crate) fn tint(self, visuals: &egui::Visuals) -> egui::Color32 {
        let base = self.base_color(visuals);
        egui::Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), self.opacity())
    }
}

/// Normalized backdrop UV of a surface over the full-window canvas.
pub(crate) fn backdrop_uv(surface: egui::Rect, viewport: egui::Rect) -> egui::Rect {
    let size = viewport.size();
    if size.x <= 0.0 || size.y <= 0.0 {
        return egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    }
    let map = |point: egui::Pos2| {
        egui::pos2(
            (point.x - viewport.min.x) / size.x,
            (point.y - viewport.min.y) / size.y,
        )
    };
    egui::Rect::from_min_max(map(surface.min), map(surface.max))
}

/// Paints one rounded glass surface whose rectangle is already known.
///
/// The blurred backdrop is drawn opaque first, replacing the sharp canvas under
/// the surface; the tint then goes over it. Without that replacement the sharp
/// canvas would still show through the transparency and the surface would read
/// as a plain translucent panel instead of frosted glass.
#[allow(
    dead_code,
    reason = "The rectangular helper is retained for glass rendering tests."
)]
pub(crate) fn paint(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: egui::Rect,
    radius: egui::CornerRadius,
    surface: GlassSurface,
) {
    for shape in surface_shapes(painter.ctx(), visuals, rect, radius, surface) {
        painter.add(shape);
    }
}

/// Paints a glass surface from a convex polygon instead of a rectangle.
#[allow(
    clippy::cast_possible_truncation,
    reason = "The tab surface is a small convex polygon with a bounded vertex count."
)]
pub(crate) fn paint_polygon(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    points: &[egui::Pos2],
    surface: GlassSurface,
) {
    if points.len() < 3 {
        return;
    }
    let bounds = egui::Rect::from_points(points);
    if let Some(texture) = textures(painter.ctx()).backdrop {
        let uv = backdrop_uv(bounds, painter.ctx().viewport_rect());
        let mut mesh = egui::Mesh {
            texture_id: texture,
            ..egui::Mesh::default()
        };
        for point in points {
            push_vertex(
                &mut mesh,
                *point,
                egui::pos2(
                    uv.min.x + (point.x - bounds.min.x) / bounds.width() * uv.width(),
                    uv.min.y + (point.y - bounds.min.y) / bounds.height() * uv.height(),
                ),
                egui::Color32::WHITE,
            );
        }
        for index in 1..points.len() - 1 {
            mesh.add_triangle(0, index as u32, (index + 1) as u32);
        }
        painter.add(egui::Shape::mesh(mesh));
        painter.add(egui::Shape::convex_polygon(
            points.to_vec(),
            surface.tint(visuals),
            egui::Stroke::NONE,
        ));
    } else {
        painter.add(egui::Shape::convex_polygon(
            points.to_vec(),
            surface.base_color(visuals),
            egui::Stroke::NONE,
        ));
    }
}

/// Shapes of one glass surface, in painting order.
///
/// Callers which only learn the surface rectangle after drawing their contents
/// reserve a shape slot first and fill it with these afterwards.
pub(crate) fn surface_shapes(
    context: &egui::Context,
    visuals: &egui::Visuals,
    rect: egui::Rect,
    radius: egui::CornerRadius,
    surface: GlassSurface,
) -> Vec<egui::Shape> {
    let Some(texture) = textures(context).backdrop else {
        return vec![egui::Shape::rect_filled(
            rect,
            radius,
            surface.base_color(visuals),
        )];
    };
    let uv = backdrop_uv(rect, context.viewport_rect());
    vec![
        egui::Shape::mesh(rounded_rect_mesh(
            rect,
            radius,
            uv,
            egui::Color32::WHITE,
            texture,
        )),
        egui::Shape::rect_filled(rect, radius, surface.tint(visuals)),
    ]
}

/// Paints a translucent glass veil, keeping the sharp interface visible.
///
/// The modal backdrop wants the frosted canvas to tint what is behind it, not
/// to replace the chrome the dialog is explaining.
pub(crate) fn paint_veil(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: egui::Rect,
    radius: egui::CornerRadius,
    surface: GlassSurface,
) {
    let context = painter.ctx();
    match textures(context).backdrop {
        Some(texture) => {
            let uv = backdrop_uv(rect, context.viewport_rect());
            painter.add(egui::Shape::mesh(rounded_rect_mesh(
                rect,
                radius,
                uv,
                surface.tint(visuals),
                texture,
            )));
        }
        None => {
            painter.rect_filled(rect, radius, surface.base_color(visuals));
        }
    }
}

/// Shows a glass dropdown menu anchored to a button.
pub(super) fn menu_button(ui: &mut egui::Ui, label: &str, contents: impl FnOnce(&mut egui::Ui)) {
    if egui::menu::is_in_menu(ui) {
        submenu_button(ui, label, contents);
        return;
    }
    let response = ui.button(label);
    popup_menu(
        ui,
        egui::Popup::menu(&response),
        GlassSurface::Menu,
        contents,
    );
}

/// Shows a hover submenu with a glass card, keeping egui's submenu machinery.
fn submenu_button(ui: &mut egui::Ui, label: &str, contents: impl FnOnce(&mut egui::Ui)) {
    ui.scope(|ui| {
        ui.style_mut().visuals.window_fill = egui::Color32::TRANSPARENT;
        ui.menu_button(label, |ui| {
            let index = ui.painter().add(egui::Shape::Noop);
            contents(ui);
            let rect = super::framed_rect(
                ui,
                ui.spacing().menu_margin,
                ui.visuals().window_stroke().width,
            );
            let shapes = surface_shapes(
                ui.ctx(),
                ui.visuals(),
                rect,
                ui.visuals().menu_corner_radius,
                GlassSurface::Menu,
            );
            ui.painter().set(index, egui::Shape::Vec(shapes));
        });
    });
}

/// Shows a popup over a glass card.
pub(super) fn popup_menu(
    ui: &egui::Ui,
    popup: egui::Popup,
    surface: GlassSurface,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let id = popup.get_id();
    let radius = ui.visuals().menu_corner_radius;
    // Paint only while the popup is open: its remembered rectangle outlives it
    // and would otherwise leave a ghost card after closing.
    if egui::Popup::is_id_open(ui.ctx(), id) {
        area_glass(
            ui.ctx(),
            egui::LayerId::new(FLOATING_ORDER, id),
            surface,
            radius,
            || {
                popup
                    .frame(super::glass_popup_frame(ui))
                    .show(contents)
                    .map(|shown| shown.response.rect)
            },
        );
    } else {
        popup.frame(super::glass_popup_frame(ui)).show(contents);
    }
}

/// Runs `contents` inside one area's layer, painting the glass card at the
/// rectangle the area reports for this frame.
///
/// Areas only know their final rectangle after they are laid out, so a card
/// painted from the remembered rectangle trails a dragged surface by one
/// frame. The reserved shape slot keeps the glass behind the contents while the
/// rectangle comes from the same frame's show response.
pub(super) fn area_glass(
    context: &egui::Context,
    layer: egui::LayerId,
    surface: GlassSurface,
    radius: egui::CornerRadius,
    contents: impl FnOnce() -> Option<egui::Rect>,
) {
    // A brand-new area runs a sizing pass with invisible contents: keep that
    // first frame transparent instead of flashing glass at a guessed rectangle.
    let first_frame = context
        .memory(|memory| memory.area_rect(layer.id))
        .is_none();
    let painter = context.layer_painter(layer);
    let index = painter.add(egui::Shape::Noop);
    let rect = contents();
    if first_frame {
        return;
    }
    let Some(rect) = rect else {
        return;
    };
    let style = context.style_of(context.theme());
    let shapes = surface_shapes(context, &style.visuals, rect, radius, surface);
    painter.set(index, egui::Shape::Vec(shapes));
}

/// Shows a floating window over a glass card painted at the same frame's rect.
pub(super) fn window_backdrop<R>(
    context: &egui::Context,
    id: egui::Id,
    window: egui::Window<'_>,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) {
    let style = context.style_of(context.theme());
    area_glass(
        context,
        egui::LayerId::new(FLOATING_ORDER, id),
        GlassSurface::Window,
        style.visuals.window_corner_radius,
        || {
            window
                .order(FLOATING_ORDER)
                .show(context, contents)
                .map(|shown| shown.response.rect)
        },
    );
}

/// Paints the full-window frosted backdrop under a modal dialog.
pub(super) fn modal_backdrop(context: &egui::Context, id: egui::Id) {
    let painter = context.layer_painter(egui::LayerId::new(egui::Order::Foreground, id));
    let style = context.style_of(context.theme());
    paint_veil(
        &painter,
        &style.visuals,
        context.viewport_rect(),
        egui::CornerRadius::ZERO,
        GlassSurface::Modal,
    );
}

/// Rounded rectangle sampling `texture`, with interpolated UVs.
///
/// The interior is a triangle fan to the centre; a one-point feather ring
/// fades the outline so the rounded corners stay smooth.
#[allow(
    clippy::cast_possible_truncation,
    reason = "A rounded rectangle has far fewer than u32::MAX vertices."
)]
fn rounded_rect_mesh(
    rect: egui::Rect,
    radius: egui::CornerRadius,
    uv: egui::Rect,
    tint: egui::Color32,
    texture: egui::TextureId,
) -> egui::Mesh {
    let mut mesh = egui::Mesh {
        texture_id: texture,
        ..egui::Mesh::default()
    };
    let size = rect.size();
    if size.x <= 0.0 || size.y <= 0.0 {
        return mesh;
    }
    let feather = EDGE_FEATHER.min(size.x / 2.0).min(size.y / 2.0);
    let inner = rounded_rect_outline(rect, radius, feather);
    let outer = rounded_rect_outline(rect, radius, 0.0);
    if inner.is_empty() || inner.len() != outer.len() {
        return mesh;
    }
    let uv_at = |point: egui::Pos2| {
        egui::pos2(
            uv.min.x + (point.x - rect.min.x) / size.x * uv.width(),
            uv.min.y + (point.y - rect.min.y) / size.y * uv.height(),
        )
    };
    append_glass_rings(&mut mesh, rect.center(), &inner, &outer, uv_at, tint);
    mesh
}

/// Appends the centre fan and the feathered ring between the two outlines.
#[allow(
    clippy::cast_possible_truncation,
    reason = "A rounded rectangle has far fewer than u32::MAX vertices."
)]
fn append_glass_rings(
    mesh: &mut egui::Mesh,
    center: egui::Pos2,
    inner: &[egui::Pos2],
    outer: &[egui::Pos2],
    uv_at: impl Fn(egui::Pos2) -> egui::Pos2,
    tint: egui::Color32,
) {
    let faded = egui::Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 0);
    let center_index = push_vertex(mesh, center, uv_at(center), tint);
    let inner_start = mesh.vertices.len() as u32;
    for point in inner {
        push_vertex(mesh, *point, uv_at(*point), tint);
    }
    let outer_start = mesh.vertices.len() as u32;
    for point in outer {
        push_vertex(mesh, *point, uv_at(*point), faded);
    }
    let count = inner.len() as u32;
    for index in 0..count {
        let next = (index + 1) % count;
        let inner_here = inner_start + index;
        let inner_next = inner_start + next;
        let outer_here = outer_start + index;
        let outer_next = outer_start + next;
        mesh.add_triangle(center_index, inner_here, inner_next);
        mesh.add_triangle(inner_here, outer_here, inner_next);
        mesh.add_triangle(inner_next, outer_here, outer_next);
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "A rounded rectangle has far fewer than u32::MAX vertices."
)]
fn push_vertex(
    mesh: &mut egui::Mesh,
    position: egui::Pos2,
    uv: egui::Pos2,
    color: egui::Color32,
) -> u32 {
    let index = mesh.vertices.len() as u32;
    mesh.vertices.push(egui::epaint::Vertex {
        pos: position,
        uv,
        color,
    });
    index
}

/// Clockwise outline of a rounded rectangle inset by `inset`.
fn rounded_rect_outline(
    rect: egui::Rect,
    radius: egui::CornerRadius,
    inset: f32,
) -> Vec<egui::Pos2> {
    let rect = rect.shrink(inset);
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Vec::new();
    }
    let largest = rect.width().min(rect.height()) / 2.0;
    let clamped = |value: u8| (f32::from(value) - inset).clamp(0.0, largest);
    // (centre, start angle, corner radius), clockwise from the top-left arc.
    let corners = [
        (
            egui::pos2(
                rect.min.x + clamped(radius.nw),
                rect.min.y + clamped(radius.nw),
            ),
            180.0_f32,
            clamped(radius.nw),
        ),
        (
            egui::pos2(
                rect.max.x - clamped(radius.ne),
                rect.min.y + clamped(radius.ne),
            ),
            270.0,
            clamped(radius.ne),
        ),
        (
            egui::pos2(
                rect.max.x - clamped(radius.se),
                rect.max.y - clamped(radius.se),
            ),
            0.0,
            clamped(radius.se),
        ),
        (
            egui::pos2(
                rect.min.x + clamped(radius.sw),
                rect.max.y - clamped(radius.sw),
            ),
            90.0,
            clamped(radius.sw),
        ),
    ];
    let mut points = Vec::with_capacity(4 * (CORNER_SEGMENTS + 1));
    for (centre, start, corner_radius) in corners {
        push_corner_arc(&mut points, centre, start, corner_radius);
    }
    points
}

/// Appends one quarter arc to a rounded outline, skipping repeated points.
fn push_corner_arc(
    points: &mut Vec<egui::Pos2>,
    centre: egui::Pos2,
    start_degrees: f32,
    radius: f32,
) {
    for segment in 0..=CORNER_SEGMENTS {
        #[allow(
            clippy::cast_precision_loss,
            reason = "The corner segment count is tiny compared with f32's exact range."
        )]
        let fraction = segment as f32 / CORNER_SEGMENTS as f32;
        let angle = (start_degrees + 90.0 * fraction).to_radians();
        let point = centre + egui::vec2(angle.cos(), angle.sin()) * radius;
        if points.last() != Some(&point) {
            points.push(point);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{GlassSurface, area_glass, backdrop_uv, rounded_rect_mesh, rounded_rect_outline};
    use bevy_egui::egui;

    fn viewport() -> egui::Rect {
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1000.0, 500.0))
    }

    /// Runs one frame of a fixed-position area with glass, returning the area
    /// rectangle and the glass rectangle painted in that same frame.
    fn run_area_frame(
        context: &egui::Context,
        id: egui::Id,
        position: egui::Pos2,
    ) -> (egui::Rect, Option<egui::Rect>) {
        let mut area_rect = egui::Rect::NOTHING;
        let mut glass_rect = None;
        let mut output = context.run_ui(egui::RawInput::default(), |_| {
            let layer = egui::LayerId::new(egui::Order::Middle, id);
            area_glass(
                context,
                layer,
                GlassSurface::Window,
                egui::CornerRadius::same(4),
                || {
                    let response = egui::Area::new(id)
                        .order(egui::Order::Middle)
                        .fixed_pos(position)
                        .show(context, |ui| {
                            ui.set_min_size(egui::vec2(100.0, 40.0));
                        });
                    area_rect = response.response.rect;
                    Some(area_rect)
                },
            );
            glass_rect = painted_glass_rect(context, layer);
        });
        output.textures_delta.clear();
        (area_rect, glass_rect)
    }

    /// First rectangle painted in the layer, which is the reserved glass slot.
    fn painted_glass_rect(context: &egui::Context, layer: egui::LayerId) -> Option<egui::Rect> {
        let mut rect = None;
        context.layer_painter(layer).for_each_shape(|clipped| {
            first_rect(&clipped.shape, &mut rect);
        });
        rect
    }

    fn first_rect(shape: &egui::Shape, rect: &mut Option<egui::Rect>) {
        if rect.is_some() {
            return;
        }
        match shape {
            egui::Shape::Rect(shape) => *rect = Some(shape.rect),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    first_rect(shape, rect);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn glass_follows_a_moved_area_in_the_same_frame() {
        let context = egui::Context::default();
        let id = egui::Id::new("glass_drag_test");
        let (first_area, first_glass) = run_area_frame(&context, id, egui::pos2(10.0, 20.0));
        let (second_area, second_glass) = run_area_frame(&context, id, egui::pos2(90.0, 70.0));
        assert_eq!(first_glass, None, "the sizing frame stays transparent");
        assert_ne!(first_area.min, second_area.min, "the area moved");
        assert_eq!(
            second_glass,
            Some(second_area),
            "the glass uses this frame's rectangle",
        );
        assert_ne!(
            second_glass,
            Some(first_area),
            "the glass must not trail the area by one frame",
        );
    }

    #[test]
    fn backdrop_uv_maps_the_window_to_the_unit_square() {
        let uv = backdrop_uv(viewport(), viewport());
        assert_eq!(uv.min, egui::pos2(0.0, 0.0));
        assert_eq!(uv.max, egui::pos2(1.0, 1.0));
    }

    #[test]
    fn backdrop_uv_follows_the_surface_over_the_window() {
        let surface = egui::Rect::from_min_max(egui::pos2(250.0, 125.0), egui::pos2(500.0, 250.0));
        let uv = backdrop_uv(surface, viewport());
        assert!((uv.min.x - 0.25).abs() < f32::EPSILON);
        assert!((uv.min.y - 0.25).abs() < f32::EPSILON);
        assert!((uv.max.x - 0.5).abs() < f32::EPSILON);
        assert!((uv.max.y - 0.5).abs() < f32::EPSILON);
    }

    #[test]
    fn backdrop_uv_handles_an_empty_viewport() {
        let empty = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(0.0, 0.0));
        assert_eq!(
            backdrop_uv(empty, empty),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        );
    }

    #[test]
    fn floating_windows_are_clearer_than_text_surfaces() {
        assert!(GlassSurface::Window.opacity() < GlassSurface::Menu.opacity());
        assert!(GlassSurface::Menu.opacity() < GlassSurface::Sidebar.opacity());
        assert_eq!(
            GlassSurface::Sidebar.opacity(),
            GlassSurface::Toolbar.opacity(),
        );
        assert!(GlassSurface::ActiveTab.opacity() > GlassSurface::InactiveTab.opacity());
        assert!(GlassSurface::Modal.opacity() < GlassSurface::Window.opacity());
    }

    #[test]
    fn tints_keep_the_visuals_color_and_take_the_surface_alpha() {
        let visuals = egui::Visuals::light();
        let tint = GlassSurface::Sidebar.tint(&visuals);
        assert_eq!(tint.a(), GlassSurface::Sidebar.opacity());
        // egui stores premultiplied colors, and the mesh shader multiplies
        // them in gamma space like egui's own renderer.
        let base = visuals.panel_fill;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "Premultiplied channels stay in 0..=255 before the cast."
        )]
        let premultiply = |channel: u8| {
            (f32::from(channel) * f32::from(GlassSurface::Sidebar.opacity()) / 255.0).round() as u8
        };
        assert_eq!(
            (tint.r(), tint.g(), tint.b()),
            (
                premultiply(base.r()),
                premultiply(base.g()),
                premultiply(base.b())
            ),
        );
        assert_eq!(GlassSurface::Modal.tint(&visuals).r(), 0);
    }

    #[test]
    fn the_mesh_stays_inside_the_surface_and_follows_its_uvs() {
        let rect = egui::Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(110.0, 70.0));
        let uv = egui::Rect::from_min_max(egui::pos2(0.2, 0.3), egui::pos2(0.4, 0.5));
        let mesh = rounded_rect_mesh(
            rect,
            egui::CornerRadius::same(8),
            uv,
            egui::Color32::WHITE,
            egui::TextureId::User(0),
        );
        assert_ne!(mesh.indices, Vec::<u32>::new());
        for vertex in &mesh.vertices {
            assert!(rect.expand(0.01).contains(vertex.pos), "{:?}", vertex.pos);
            assert!(uv.expand(0.01).contains(vertex.uv), "{:?}", vertex.uv);
        }
        // The centre vertex sits at the centre of both the rect and its UV.
        let centre = mesh.vertices[0];
        assert!((centre.pos - rect.center()).length() < 1e-6);
        assert!((centre.uv - uv.center()).length() < 1e-6);
        assert_eq!(mesh.texture_id, egui::TextureId::User(0));
    }

    #[test]
    fn the_outline_follows_the_corner_radius() {
        let rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(100.0, 50.0));
        let square = rounded_rect_outline(rect, egui::CornerRadius::ZERO, 0.0);
        let rounded = rounded_rect_outline(rect, egui::CornerRadius::same(10), 0.0);
        assert!(rounded.len() > square.len());
        // A square outline reaches the exact corner; a rounded one does not.
        assert!(square.contains(&egui::pos2(0.0, 0.0)));
        assert!(!rounded.contains(&egui::pos2(0.0, 0.0)));
        assert!(rounded.iter().all(|point| rect.contains(*point)));
    }
}
