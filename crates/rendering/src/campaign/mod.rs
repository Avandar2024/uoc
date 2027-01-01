//! Standalone gallery of static cinematic pages. No battle or campaign state.
use crate::art::Error;
use bevy::{
    asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path},
    prelude::*,
    reflect::TypePath,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
    sprite_render::{Material2d, Material2dPlugin},
};
use std::{path::Path, sync::Arc, thread::JoinHandle};
use uoc_assets::campaign::{Gallery, Layers, MaskCache, Projection};

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
struct Overlay {
    #[texture(0)]
    #[sampler(1)]
    paper: Handle<Image>,
    #[texture(2, dimension = "2d_array")]
    current: Handle<Image>,
    #[texture(3, dimension = "2d_array")]
    previous: Handle<Image>,
    #[uniform(4)]
    inverse: Mat4,
    #[uniform(5)]
    crop: Vec4,
    #[uniform(6)]
    order: UVec4,
    #[uniform(7)]
    old_order: UVec4,
    #[uniform(8)]
    controls: Vec4,
    #[uniform(9)]
    border: Vec4,
}
impl Material2d for Overlay {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("campaign.wesl")).with_source("embedded"),
        )
    }
}

// The page camera looks toward local +Z with -Y up. Keep a right-handed
// view and reject a degenerate direction instead of choosing a fallback axis.
fn page_view(eye: Vec3, rot: Quat) -> Option<Mat4> {
    let target = eye + rot * Vec3::Z;
    let forward = (target - eye).try_normalize()?;
    let right = forward.cross(rot * Vec3::NEG_Y).try_normalize()?;
    let basis = Mat3::from_rows(right, right.cross(forward), -forward);
    Some(Mat4::from_mat3_translation(basis, basis * -eye))
}

// Restrict the configured perspective projection to the map plane. Inverting
// its 3x3 homography lets the fragment shader recover reference-map UVs.
fn mapping(p: &Projection, map: &str, aspect: f32) -> Result<(Mat4, Vec4, Vec4), Error> {
    let missing = || Error::Format("campaign map projection");
    let [x, y, z, angle] = *p.map_transforms.get(map).ok_or_else(missing)?;
    let [sx, sy, sz] = *p.map_sizes.get(map).ok_or_else(missing)?;
    let crop = Vec4::from(*p.map_uv_rect.get(map).ok_or_else(missing)?);
    let [bx, by] = *p.map_border_size.get(map).ok_or_else(missing)?;
    if !(0.0..180.).contains(&p.camera_fovy)
        || p.camera_fovy == 0.
        || !crop.is_finite()
        || crop.z <= 0.
        || crop.w <= 0.
        || !(0.0..0.5).contains(&bx)
        || !(0.0..0.5).contains(&by)
    {
        return Err(missing());
    }
    let [h, pitch, b] = p.camera_hpb.map(f32::to_radians);
    let rot = Quat::from_euler(EulerRot::YXZ, h, pitch, b);
    let eye = Vec3::from(p.camera_pos);
    let m = bevy::math::proj::perspective(p.camera_fovy.to_radians(), aspect, 0.01, 1000.)
        * page_view(eye, rot).ok_or_else(missing)?
        * Mat4::from_rotation_y(angle.to_radians())
        * Mat4::from_translation(Vec3::new(x, y, z));
    let xyw = |v: Vec4| Vec3::new(v.x, v.y, v.w);
    let plane = Mat3::from_cols(
        xyw(m.x_axis * sx),
        xyw(m.z_axis * sz),
        xyw(m.w_axis + m.y_axis * sy),
    );
    if !plane.is_finite() || plane.determinant().abs() < 1e-7 {
        return Err(missing());
    }
    Ok((
        Mat4::from_mat3(plane.inverse()),
        crop,
        Vec4::new(bx, by, 0., 0.),
    ))
}

fn upload(images: &mut Assets<Image>, layers: Layers) -> Handle<Image> {
    let [width, height] = layers.size;
    images.add(Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 4,
        },
        TextureDimension::D2,
        layers.rg,
        TextureFormat::Rg8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    ))
}

#[derive(Component)]
struct Canvas;
type Job = JoinHandle<(MaskCache, Result<Layers, uoc_assets::Error>)>;
#[derive(Resource)]
struct Browser {
    gallery: Arc<Gallery>,
    index: usize,
    material: Handle<Overlay>,
    cache: MaskCache,
    loading: Option<(usize, Job)>,
    aspect: f32,
    zoom: f32,
    center: Vec2,
    progress: f32,
    hatching: bool,
}

pub fn install(app: &mut App, source: &Path, directory: &Path) -> Result<(), Error> {
    let gallery = Gallery::open(source, directory)?;
    let page = &gallery.pages[0];
    let paper = gallery.backdrop(page)?;
    let aspect = paper.width as f32 / paper.height as f32;
    let (inverse, crop, border) = mapping(&gallery.projection, &page.map, aspect)?;
    let mut cache = MaskCache::default();
    let layers = cache.load(&gallery, page)?;
    let order = UVec4::from(layers.order);
    embedded_asset!(app, "campaign.wesl");
    app.add_plugins(Material2dPlugin::<Overlay>::default())
        .add_systems(Update, browse);
    let world = app.world_mut();
    let mut images = world.resource_mut::<Assets<Image>>();
    let paper = images.add(crate::art::image(
        paper,
        crate::texture::TextureRole::Diffuse,
    )?);
    let current = upload(&mut images, layers);
    let material = world.resource_mut::<Assets<Overlay>>().add(Overlay {
        paper,
        previous: current.clone(),
        current,
        inverse,
        crop,
        border,
        order,
        old_order: order,
        controls: Vec4::new(-1., -1., 1., 1.),
    });
    let quad = world
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::new(1., 1.));
    world.spawn(Camera2d);
    world.spawn((
        Canvas,
        Mesh2d(quad),
        MeshMaterial2d(material.clone()),
        Transform::default(),
    ));
    world.insert_resource(ClearColor(Color::srgb(0.035, 0.045, 0.055)));
    world.insert_resource(Browser {
        gallery: Arc::new(gallery),
        index: 0,
        material,
        cache,
        loading: None,
        aspect,
        zoom: 1.,
        center: Vec2::ZERO,
        progress: 1.,
        hatching: true,
    });
    Ok(())
}

fn browse(
    mut browser: ResMut<Browser>,
    mut window: Single<&mut Window>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut canvas: Single<&mut Transform, With<Canvas>>,
    mut materials: ResMut<Assets<Overlay>>,
    mut images: ResMut<Assets<Image>>,
) {
    let b = &mut *browser;
    let Some(mut mat) = materials.get_mut(&b.material) else {
        return;
    };
    if b.loading.as_ref().is_some_and(|(_, job)| job.is_finished())
        && let Some((index, job)) = b.loading.take()
    {
        let loaded = job
            .join()
            .map_err(|_| Error::Format("campaign layer worker"))
            .and_then(|(cache, result)| {
                b.cache = cache;
                let layers = result?;
                let page = &b.gallery.pages[index];
                let same = page.map == b.gallery.pages[b.index].map;
                if !same {
                    let paper = b.gallery.backdrop(page)?;
                    let aspect = paper.width as f32 / paper.height as f32;
                    let (inverse, crop, border) =
                        mapping(&b.gallery.projection, &page.map, aspect)?;
                    mat.paper = images.add(crate::art::image(
                        paper,
                        crate::texture::TextureRole::Diffuse,
                    )?);
                    mat.inverse = inverse;
                    mat.crop = crop;
                    mat.border = border;
                    b.aspect = aspect;
                    b.center = Vec2::ZERO;
                    b.zoom = 1.;
                }
                mat.previous = mat.current.clone();
                mat.old_order = mat.order;
                mat.order = UVec4::from(layers.order);
                mat.current = upload(&mut images, layers);
                b.index = index;
                b.progress = if same { 0. } else { 1. };
                Ok(())
            });
        if let Err(e) = loaded {
            warn!("Cannot display campaign page: {e}");
        }
    }
    let count = b.gallery.pages.len();
    let axis = |a, c| (keys.pressed(a) as i32 - keys.pressed(c) as i32) as f32;
    let step = keys.just_pressed(KeyCode::ArrowRight) as isize
        - keys.just_pressed(KeyCode::ArrowLeft) as isize;
    if step != 0 && b.loading.is_none() && count > 1 {
        let index = (b.index as isize + step).rem_euclid(count as isize) as usize;
        let gallery = b.gallery.clone();
        let mut cache = std::mem::take(&mut b.cache);
        b.loading = Some((
            index,
            std::thread::spawn(move || {
                let result = cache.load(&gallery, &gallery.pages[index]);
                (cache, result)
            }),
        ));
    }
    let dt = time.delta_secs();
    b.progress = (b.progress + dt * 1.4).min(1.);
    if b.progress >= 1. && mat.previous != mat.current {
        mat.previous = mat.current.clone();
        mat.old_order = mat.order;
    }
    if keys.just_pressed(KeyCode::KeyH) {
        b.hatching = !b.hatching;
    }
    b.zoom = (b.zoom * (axis(KeyCode::Equal, KeyCode::Minus) * dt * 1.8).exp()).clamp(1., 5.);
    b.center += Vec2::new(
        axis(KeyCode::KeyA, KeyCode::KeyD),
        axis(KeyCode::KeyS, KeyCode::KeyW),
    ) * dt
        * 500.;
    if keys.just_pressed(KeyCode::Home) {
        b.zoom = 1.;
        b.center = Vec2::ZERO;
    }
    let viewport = Vec2::new(window.width(), window.height());
    if viewport.min_element() <= 0. {
        return;
    }
    let size = Vec2::new(b.aspect, 1.) * viewport.y.min(viewport.x / b.aspect) * b.zoom;
    let bound = (size - viewport).max(Vec2::ZERO) * 0.5;
    b.center = b.center.clamp(-bound, bound);
    canvas.scale = size.extend(1.);
    canvas.translation = b.center.extend(0.);
    let mouse = window
        .cursor_position()
        .map(|p| (p - viewport * 0.5 - b.center * Vec2::new(1., -1.)) / size + 0.5)
        .unwrap_or(Vec2::splat(-1.));
    let controls = Vec4::new(mouse.x, mouse.y, b.progress, b.hatching as u8 as f32);
    if mat.controls != controls {
        mat.controls = controls;
    }
    let title = format!(
        "{}   {}/{}   |   ← → Pages   ± Zoom   WASD Pan   H Hatch   Home Reset{}",
        b.gallery.pages[b.index].title,
        b.index + 1,
        count,
        if b.loading.is_some() {
            "   Loading…"
        } else {
            ""
        }
    );
    if window.title != title {
        window.title = title;
    }
}

#[test]
fn page_view_centers_the_eye_and_preserves_camera_axes() {
    let eye = Vec3::new(3., 4., -2.);
    let rot = Quat::from_euler(EulerRot::YXZ, 0.8, 0.6, -0.3);
    let view = page_view(eye, rot).unwrap();
    assert!(view.transform_point3(eye).abs_diff_eq(Vec3::ZERO, 1e-5));
    for (local, expected) in [
        (Vec3::X, Vec3::X),
        (Vec3::NEG_Y, Vec3::Y),
        (Vec3::Z, Vec3::NEG_Z),
    ] {
        assert!(
            view.transform_vector3(rot * local)
                .abs_diff_eq(expected, 1e-5)
        );
    }
    assert!(page_view(Vec3::splat(f32::MAX), Quat::IDENTITY).is_none());
}

#[test]
fn overhead_map_recovers_plane_coordinates_at_wide_aspect() {
    let mut p = Projection {
        camera_fovy: 90.,
        camera_pos: [0., 2., 0.],
        camera_hpb: [0., 90., 0.],
        map_sizes: [("map".into(), [2., 0., 1.])].into(),
        map_transforms: [("map".into(), [0.; 4])].into(),
        map_uv_rect: [("map".into(), [0., 0., 1., 1.])].into(),
        map_border_size: [("map".into(), [0.1, 0.2])].into(),
    };
    let (inverse, crop, border) = mapping(&p, "map", 2.).unwrap();
    // At height two the plane covers half of the viewport on both axes.
    let corner = inverse * Vec4::new(0.5, -0.5, 1., 0.);
    assert!((corner.truncate() / corner.z).abs_diff_eq(Vec3::ONE, 1e-5));
    assert_eq!(crop, Vec4::new(0., 0., 1., 1.));
    assert_eq!(border, Vec4::new(0.1, 0.2, 0., 0.));

    p.camera_pos = [0.; 3];
    assert!(mapping(&p, "map", 2.).is_err());
}
