//! Fixed-angle camera controls in diagnostic world space, unrelated to map hexes.
use bevy::{
    ecs::system::SystemParam,
    input::mouse::{AccumulatedMouseScroll, MouseScrollPixelsPerLine},
    prelude::*,
};

#[derive(Component)]
pub(super) struct MapCamera {
    focus: Vec3,
    height: f32,
}

impl Default for MapCamera {
    fn default() -> Self {
        Self {
            focus: Vec3::ZERO,
            height: 35.,
        }
    }
}

impl MapCamera {
    pub(super) fn transform(&self) -> Transform {
        Transform::from_translation(self.focus + Vec3::new(0., self.height, self.height))
            .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_4))
    }

    fn navigate(&mut self, direction: Vec2, seconds: f32, scroll: f32) {
        self.height = (self.height * (-0.15 * scroll).exp()).clamp(3., 120.);
        let step = direction.normalize_or_zero() * self.height * seconds.min(0.1);
        self.focus += Vec3::new(step.x, 0., step.y);
    }
}

#[derive(SystemParam)]
pub(super) struct NavigationInput<'w> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    scroll: Res<'w, AccumulatedMouseScroll>,
    conversion: Res<'w, MouseScrollPixelsPerLine>,
}

pub(super) fn navigate_camera(
    frame: Option<Res<uoc_presentation::VisibleFrame>>,
    layout: Option<Res<crate::RenderSpatialLayout>>,
    mut fitted: Local<bool>,
    input: NavigationInput,
    time: Res<Time>,
    camera: Single<(&mut MapCamera, &mut Transform)>,
    inspected: super::InspectedMarker,
) {
    let keys = &input.keys;
    let axis =
        |positive, negative| (keys.pressed(positive) as i8 - keys.pressed(negative) as i8) as f32;
    let direction = Vec2::new(
        axis(KeyCode::ArrowRight, KeyCode::ArrowLeft),
        axis(KeyCode::ArrowDown, KeyCode::ArrowUp),
    );
    let lines = input.scroll.to_lines(&input.conversion).delta.y;
    let (mut camera, mut transform) = camera.into_inner();
    if (!*fitted || keys.just_pressed(KeyCode::Home))
        && let (Some(scope), Some(layout)) =
            (frame.as_ref().and_then(|f| f.scope()), layout.as_ref())
    {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        for at in scope
            .visible_hexes()
            .iter()
            .filter_map(|id| layout.position(*id))
        {
            min = min.min(at);
            max = max.max(at);
        }
        if min.is_finite() {
            let span = max - min;
            camera.focus = (min + max) * 0.5 + Vec3::Z * span.z * 0.1;
            camera.height = ((span.z + 1.) * 0.94)
                .max((span.x + 1.) * 0.76)
                .clamp(3., 120.);
            *fitted = true;
            *transform = camera.transform();
        }
    }
    if keys.just_pressed(KeyCode::Home) {
        if !*fitted {
            *camera = MapCamera::default();
        }
    } else if keys.just_pressed(KeyCode::KeyF) {
        let Some(at) = super::inspected_position(&inspected) else {
            return;
        };
        camera.focus = at;
    } else if direction != Vec2::ZERO || lines != 0. {
        camera.navigate(direction, time.delta_secs(), lines);
    } else {
        return;
    }
    *transform = camera.transform();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_shortcut_requires_a_visible_pose_and_retains_zoom() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time>()
            .init_resource::<AccumulatedMouseScroll>()
            .init_resource::<MouseScrollPixelsPerLine>()
            .add_systems(Update, navigate_camera);
        let camera = MapCamera {
            height: 8.,
            ..Default::default()
        };
        let id = app.world_mut().spawn((camera.transform(), camera)).id();
        let at = Vec3::new(9., 4., -7.);
        let marker = app
            .world_mut()
            .spawn((
                crate::RenderPose::Located(at),
                Visibility::Hidden,
                uoc_presentation::InspectedObject,
                crate::RenderBound,
            ))
            .id();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyF);
        app.update();
        assert_eq!(app.world().get::<MapCamera>(id).unwrap().focus, Vec3::ZERO);
        app.world_mut()
            .entity_mut(marker)
            .insert(Visibility::Visible);
        // No InputPlugin here: the just-pressed state is retained for this second invocation.
        app.update();
        assert_eq!(
            app.world().get::<Transform>(id).unwrap().translation,
            at + Vec3::new(0., 8., 8.)
        );
    }

    #[test]
    fn zoom_is_bounded_and_preserves_focus() {
        let mut camera = MapCamera::default();
        camera.navigate(Vec2::ONE, 0.1, 0.);
        let focus = camera.focus;
        assert!((focus.length() - 3.5).abs() < 1e-5);
        camera.navigate(Vec2::ZERO, 0., 1000.);
        assert_eq!(camera.height, 3.);
        camera.navigate(Vec2::ZERO, 0., -1000.);
        assert_eq!(camera.height, 120.);
        assert_eq!(camera.focus, focus);
    }
}
