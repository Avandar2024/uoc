use super::*;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};

/// Local Y-up display grid. Columns advance along +X, rows along +Z.
/// Heights are already in display units. Place the chunk with its Transform.
pub struct GridTerrainMeshBuilder {
    pub spacing: Vec2,
}

impl TerrainMeshBuilder for GridTerrainMeshBuilder {
    fn build(&self, heights: &HeightField) -> Result<Mesh, TerrainError> {
        let samples = heights.view();
        self.mesh(heights.shape(), |r, c| samples[[r, c]])
    }
}

impl GridTerrainMeshBuilder {
    fn mesh(
        &self,
        (rows, cols): (usize, usize),
        sample: impl Fn(usize, usize) -> f32,
    ) -> Result<Mesh, TerrainError> {
        let count = rows
            .checked_mul(cols)
            .ok_or(TerrainError::InvalidTileLayout)?;
        if rows < 2
            || cols < 2
            || count > u32::MAX as usize
            || !self.spacing.is_finite()
            || self.spacing.min_element() <= 0.
        {
            return Err(TerrainError::InvalidTileLayout);
        }
        let mut positions = Vec::with_capacity(count);
        let mut uv = Vec::with_capacity(count);
        let mut indices = Vec::with_capacity((rows - 1) * (cols - 1) * 6);
        for r in 0..rows {
            for c in 0..cols {
                let h = sample(r, c);
                if !h.is_finite() {
                    return Err(TerrainError::NonFiniteSample);
                }
                let x = c as f32 * self.spacing.x;
                let z = r as f32 * self.spacing.y;
                if !x.is_finite() || !z.is_finite() {
                    return Err(TerrainError::InvalidTileLayout);
                }
                positions.push([x, h, z]);
                uv.push([c as f32 / (cols - 1) as f32, r as f32 / (rows - 1) as f32]);
                if r + 1 < rows && c + 1 < cols {
                    let a = (r * cols + c) as u32;
                    let b = a + cols as u32;
                    indices.extend([a, b, a + 1, a + 1, b, b + 1]);
                }
            }
        }
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        mesh.insert_indices(Indices::U32(indices));
        mesh.compute_area_weighted_normals();
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            return Err(TerrainError::InvalidNormals);
        };
        if normals
            .iter()
            .any(|n| !Vec3::from(*n).is_normalized() || n[1] <= 0.)
        {
            return Err(TerrainError::InvalidNormals);
        }
        mesh.generate_tangents()
            .map_err(|_| TerrainError::InvalidNormals)?;
        Ok(mesh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slope_uses_physical_spacing_and_upward_winding() {
        let grid = GridTerrainMeshBuilder {
            spacing: Vec2::new(2., 3.),
        };
        let mesh = grid.mesh((2, 3), |_, c| c as f32 * 2.).unwrap();
        assert_eq!(mesh.count_vertices(), 6);
        assert_eq!(mesh.indices().unwrap().len(), 12);
        assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT));
        let Some(VertexAttributeValues::Float32x3(ns)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!()
        };
        for n in ns {
            assert!(Vec3::from(*n).abs_diff_eq((Vec3::Y - Vec3::X).normalize(), 1e-5));
        }
    }
    #[test]
    fn rejects_invalid_grid_before_emitting_mesh() {
        let grid = GridTerrainMeshBuilder { spacing: Vec2::ONE };
        assert!(matches!(
            grid.mesh((1, 2), |_, _| 0.),
            Err(TerrainError::InvalidTileLayout)
        ));
        assert!(matches!(
            grid.mesh((2, 2), |_, _| f32::NAN),
            Err(TerrainError::NonFiniteSample)
        ));
    }
}
