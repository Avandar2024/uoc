//! Optional debug visuals, not licensed game assets or production art.
//! Uses only Bevy's built-in PBR; install **after** DefaultPlugins.
mod flag;
mod navigation;
use crate::visuals::VisualAssetCatalog;
use bevy::anti_alias::fxaa::Fxaa;
use bevy::pbr::ScreenSpaceAmbientOcclusion;
use bevy::prelude::*;
use navigation::{MapCamera, navigate_camera};

fn install_debug_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(flag::mesh());
    let mut marker = |base_color| {
        materials.add(StandardMaterial {
            base_color,
            perceptual_roughness: 0.87,
            reflectance: 0.22,
            ..default()
        })
    };
    let own = marker(Color::srgb(0.12, 0.32, 0.51));
    let contact = marker(Color::srgb(0.64, 0.19, 0.115));
    let hq = marker(Color::srgb(0.13, 0.46, 0.28));
    let objective = marker(Color::srgb(0.95, 0.8, 0.15));
    commands.insert_resource(VisualAssetCatalog::new(mesh, own, contact, hq, objective));
}

fn spawn_debug_camera(mut commands: Commands) {
    let map_camera = MapCamera::default();
    commands.spawn((
        Camera3d::default(),
        Msaa::Off,
        Fxaa::default(),
        ScreenSpaceAmbientOcclusion::default(),
        map_camera.transform(),
        map_camera,
    ));
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: true,
            illuminance: 22000.,
            ..default()
        },
        Transform::from_xyz(-12.0, 8.0, -5.0).looking_at(Vec3::ZERO, Vec3::Y),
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
        gizmos.circle(
            Isometry3d::new(
                at + Vec3::Y * 0.025,
                Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            ),
            0.4,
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
                (navigate_camera, draw_inspection_outline, draw_layers)
                    .after(uoc_presentation::BridgeStage::Animate),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_camera_and_light_enable_native_render_passes() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_debug_camera);
        app.update();
        let (fxaa, msaa, _) = app
            .world_mut()
            .query_filtered::<(&Fxaa, &Msaa, &ScreenSpaceAmbientOcclusion), With<Camera3d>>()
            .single(app.world())
            .unwrap();
        assert!(fxaa.enabled);
        assert_eq!(*msaa, Msaa::Off);
        let light = app
            .world_mut()
            .query::<&DirectionalLight>()
            .single(app.world())
            .unwrap();
        assert!(light.shadow_maps_enabled);
    }
}

/// Draw one cell in the diagnostic board's unit-scale layout.
pub fn outline_cell(gizmos: &mut Gizmos, at: Vec3, layer: crate::OverlayLayer) {
    use crate::OverlayLayer::*;
    let (width, color) = match layer {
        Selection => (0.96, Color::WHITE),
        MovementPreview => (0.84, Color::srgb(0.2, 0.92, 0.8)),
        AttackPreview => (0.72, Color::srgb(1., 0.32, 0.19)),
        SupplyPreview => (0.60, Color::srgb(1., 0.84, 0.2)),
        FrontlinePreview => (0.48, Color::srgb(0.85, 0.55, 1.)),
    };
    let center = at + Vec3::Y * 0.04;
    for i in 0..6 {
        gizmos.line(
            center + corner(i) * width,
            center + corner((i + 1) % 6) * width,
            color,
        );
    }
}

fn draw_layers(
    mut gizmos: Gizmos,
    frame: Res<uoc_presentation::VisibleFrame>,
    layout: Res<crate::RenderSpatialLayout>,
    registry: Res<crate::OverlayRegistry>,
) {
    use crate::OverlayLayer::*;
    let Some(scope) = frame.scope() else { return };
    for layer in [
        Selection,
        MovementPreview,
        AttackPreview,
        SupplyPreview,
        FrontlinePreview,
    ] {
        let Some(cells) = registry.cells(layer) else {
            continue;
        };
        for &id in cells.intersection(scope.visible_hexes()) {
            if let Some(at) = layout.position(id) {
                outline_cell(&mut gizmos, at, layer);
            }
        }
    }
}

// Unit row pitch leaves a small gap between neighboring faces.
pub const CELL_RADIUS: f32 = 0.573;

fn corner(i: usize) -> Vec3 {
    let angle = i as f32 * std::f32::consts::FRAC_PI_3;
    Vec3::new(angle.cos(), 0., -angle.sin()) * CELL_RADIUS
}

pub fn inside_cell(delta: Vec3) -> bool {
    let z = delta.z.abs() / 3f32.sqrt();
    z <= CELL_RADIUS * 0.5 && delta.x.abs() + z <= CELL_RADIUS
}

pub fn cell_mesh() -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default());
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        (0..6).map(|i| corner(i).to_array()).collect::<Vec<_>>(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        (0..6)
            .map(|i| {
                let p = corner(i) / (2. * CELL_RADIUS);
                [0.5 + p.x, 0.5 + p.z]
            })
            .collect::<Vec<_>>(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![Vec3::Y.to_array(); 6]);
    mesh.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3, 0, 3, 4, 0, 4, 5]));
    mesh
}

#[test]
fn picking_matches_hex_faces_and_excludes_gaps() {
    for i in 0..6 {
        assert!(inside_cell(corner(i) * 0.999));
        assert!(!inside_cell(corner(i) * 1.001));
        assert!(!inside_cell((corner(i) + corner((i + 1) % 6)) * 0.52));
    }
    assert!(!inside_cell(Vec3::Z * 0.5));
}
