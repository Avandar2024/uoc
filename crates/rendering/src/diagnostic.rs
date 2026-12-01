//! Optional debug visuals, not licensed game assets or production art.
//! Uses only Bevy's built-in PBR; install **after** DefaultPlugins.
mod navigation;
use crate::visuals::VisualAssetCatalog;
use bevy::prelude::*;
use navigation::{MapCamera, navigate_camera};

fn install_debug_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(Cuboid::new(0.8, 0.35, 0.8));
    let own = materials.add(Color::srgb(0.18, 0.50, 0.90));
    let contact = materials.add(Color::srgb(0.9, 0.30, 0.2));
    let hq = materials.add(Color::srgb(0.3, 0.8, 0.5));
    let objective = materials.add(Color::srgb(0.95, 0.8, 0.15));
    commands.insert_resource(VisualAssetCatalog::new(mesh, own, contact, hq, objective));
}

fn spawn_debug_camera(mut commands: Commands) {
    let map_camera = MapCamera::default();
    commands.spawn((Camera3d::default(), map_camera.transform(), map_camera));
    commands.spawn((
        DirectionalLight::default(),
        Transform::from_xyz(10.0, 20.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

type InspectedMarker<'w, 's> = Query<
    'w,
    's,
    (&'static crate::RenderPose, &'static Visibility),
    (
        With<uoc_presentation::InspectedObject>,
        With<crate::RenderBound>,
    ),
>;

fn inspected_position(markers: &InspectedMarker) -> Option<Vec3> {
    match markers.single().ok()? {
        (crate::RenderPose::Located(at), Visibility::Visible) => Some(*at),
        _ => None,
    }
}

fn draw_inspection_outline(mut gizmos: Gizmos, inspected: InspectedMarker) {
    if let Some(at) = inspected_position(&inspected) {
        gizmos.cube(
            Transform::from_translation(at).with_scale(Vec3::new(1.0, 0.55, 1.0)),
            Color::WHITE,
        );
    }
}

pub struct DiagnosticRenderingPlugin;
impl Plugin for DiagnosticRenderingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (install_debug_assets, spawn_debug_camera))
            .add_systems(
                Update,
                (navigate_camera, draw_inspection_outline)
                    .after(uoc_presentation::BridgeStage::Animate),
            );
    }
}
