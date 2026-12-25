//! Shared upright pennant for contacts and objects without a model.
use bevy::{mesh::PrimitiveTopology, prelude::*};

pub(super) fn mesh() -> Mesh {
    let mut points = Vec::new();
    let mut colors = Vec::new();
    let mut quad = |[a, b, c, d]: [[f32; 3]; 4], shade: f32| {
        points.extend([a, b, c, a, c, d, d, c, a, c, b, a]);
        colors.extend([[shade, shade, shade, 1.]; 12]);
    };
    let (r, h) = (0.014, 0.42);
    for i in 0..6 {
        let edge = |k: f32, y| {
            let a = k * std::f32::consts::FRAC_PI_3;
            [r * a.cos(), y, r * a.sin()]
        };
        let a = i as f32;
        quad(
            [
                edge(a, -0.1),
                edge(a + 1., -0.1),
                edge(a + 1., h),
                edge(a, h),
            ],
            0.18,
        );
    }
    quad(
        [
            [0., 0.23, 0.],
            [0.11, 0.21, 0.03],
            [0.11, 0.38, 0.03],
            [0., 0.4, 0.],
        ],
        1.,
    );
    quad(
        [
            [0.11, 0.21, 0.03],
            [0.22, 0.23, 0.],
            [0.22, 0.38, 0.],
            [0.11, 0.38, 0.03],
        ],
        0.83,
    );
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.compute_flat_normals();
    mesh
}
