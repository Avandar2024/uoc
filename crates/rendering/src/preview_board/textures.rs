//! Original diagnostic cartography. Each surface has one immutable texture.
use super::*;
use BoardTerrain::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

const SIZE: u32 = 64;

fn texture(kind: BoardTerrain, base: [u8; 3]) -> Image {
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let grain = ((x * 157 + y * 263 + x * y * 19) % 13) as i16 - 6;
            let row = y % 16;
            let dx = ((x + 8 * (y / 16 % 2)) % 16).abs_diff(8);
            let wave = (3. * (x as f32 * std::f32::consts::TAU / 32.).sin() + 4.) as u32;
            let ink = match kind {
                Forest if (3..=12).contains(&row) && dx <= (row - 2) / 2 => -33,
                Forest if dx == 0 && row > 12 => -26,
                City if x % 16 < 12 && y % 12 < 9 => 26,
                City => -22,
                Mountain if row.abs_diff(3 + dx) <= 1 => 54,
                Hills if row == 5 + dx * dx / 8 => 29,
                Sea if row == wave && dx < 6 => 35,
                Desert if row == wave => -22,
                Marsh if row % 6 == 0 && dx < 5 => 29,
                Bocage if x % 21 < 3 || row < 2 => -36,
                Tundra if dx < 2 && row < 3 => 30,
                Open if (x + y) % 10 < 2 => 9,
                _ => 0,
            };
            pixels.extend(base.map(|v| (i16::from(v) + grain + ink).clamp(0, 255) as u8));
            pixels.push(255);
        }
    }
    Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

pub(super) fn palette(
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
) -> BTreeMap<BoardTerrain, Handle<StandardMaterial>> {
    [
        (Sea, [45, 109, 149]),
        (Open, [158, 169, 109]),
        (Forest, [68, 117, 85]),
        (City, [159, 128, 111]),
        (Mountain, [126, 119, 112]),
        (Hills, [159, 145, 95]),
        (Desert, [211, 177, 119]),
        (Marsh, [94, 142, 130]),
        (Bocage, [122, 151, 85]),
        (Tundra, [164, 173, 162]),
    ]
    .into_iter()
    .map(|(kind, color)| {
        let handle = materials.add(StandardMaterial {
            base_color_texture: Some(images.add(texture(kind, color))),
            perceptual_roughness: 0.94,
            ..default()
        });
        (kind, handle)
    })
    .collect()
}
