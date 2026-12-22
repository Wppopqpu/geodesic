//! Camera requests from toolbar view controls.

use bevy::prelude::*;

use crate::state::{GuiState, ViewRequest};

use super::view::next_zoom_scale;

/// Scale factor of one zoom-in step; its reciprocal zooms out.
const ZOOM_IN_FACTOR: f32 = 0.8;

/// Default camera scale shared with the SVG exporter.
#[allow(
    clippy::cast_possible_truncation,
    reason = "The camera projection stores the shared view constant as f32."
)]
const NORMAL_SCALE: f32 = geodesic_presentation::NORMAL_WORLD_PER_PIXEL as f32;

/// Applies a deferred toolbar request to the camera.
pub(crate) fn apply_view_requests(
    mut camera: Query<(&mut Transform, &mut Projection), With<Camera2d>>,
    mut state: ResMut<GuiState>,
) {
    let Some(request) = state.view_request.take() else {
        return;
    };
    let Ok((mut transform, mut projection)) = camera.single_mut() else {
        return;
    };
    let Projection::Orthographic(orthographic) = projection.as_mut() else {
        return;
    };
    apply_view_request(request, &mut transform, orthographic);
}

/// Applies one request, clamping zoom to finite positive scales.
pub(crate) fn apply_view_request(
    request: ViewRequest,
    transform: &mut Transform,
    projection: &mut OrthographicProjection,
) {
    match request {
        ViewRequest::ZoomIn => {
            if let Some(scale) = next_zoom_scale(projection.scale, ZOOM_IN_FACTOR) {
                projection.scale = scale;
            }
        }
        ViewRequest::ZoomOut => {
            if let Some(scale) = next_zoom_scale(projection.scale, ZOOM_IN_FACTOR.recip()) {
                projection.scale = scale;
            }
        }
        ViewRequest::Reset => {
            projection.scale = NORMAL_SCALE;
            transform.translation.x = 0.0;
            transform.translation.y = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{NORMAL_SCALE, ZOOM_IN_FACTOR, apply_view_request};
    use crate::state::ViewRequest;
    use bevy::prelude::{OrthographicProjection, Transform};

    #[test]
    fn zoom_in_shrinks_and_zoom_out_grows_the_world_span() {
        let mut transform = Transform::default();
        let mut projection = OrthographicProjection::default_2d();
        let initial = projection.scale;
        apply_view_request(ViewRequest::ZoomIn, &mut transform, &mut projection);
        assert!((projection.scale - initial * ZOOM_IN_FACTOR).abs() < f32::EPSILON);
        apply_view_request(ViewRequest::ZoomOut, &mut transform, &mut projection);
        assert!((projection.scale - initial).abs() < 1e-6);
    }

    #[test]
    fn reset_restores_the_default_scale_and_center() {
        let mut transform =
            Transform::from_xyz(3.0, -4.0, 1.0).with_scale(bevy::prelude::Vec3::splat(2.0));
        let mut projection = OrthographicProjection {
            scale: 0.5,
            ..OrthographicProjection::default_2d()
        };
        apply_view_request(ViewRequest::Reset, &mut transform, &mut projection);
        assert!((projection.scale - NORMAL_SCALE).abs() < 1e-9);
        assert_eq!(
            transform.translation,
            bevy::prelude::Vec3::new(0.0, 0.0, 1.0)
        );
    }
}
