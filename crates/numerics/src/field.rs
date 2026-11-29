//! CPU raster/field interface; row/column origin and physical coordinate mapping remain unresolved.
pub use crate::error::FieldError;
use ndarray::{Array2, Array3, ArrayView2, ArrayView3};

#[derive(Clone, Debug, PartialEq)]
pub struct HeightField {
    samples: Array2<f32>,
}
impl HeightField {
    pub fn from_array(samples: Array2<f32>) -> Self {
        Self { samples }
    }
    pub fn view(&self) -> ArrayView2<'_, f32> {
        self.samples.view()
    }
    pub fn shape(&self) -> (usize, usize) {
        self.samples.dim()
    }
}

/// Geometry grid follows the heightmap's NxMx3 layout; row/column-to-world mapping TBD.
#[derive(Clone, Debug, PartialEq)]
pub struct PositionField {
    samples: Array3<f32>,
}
impl PositionField {
    pub fn from_array(samples: Array3<f32>) -> Result<Self, FieldError> {
        if samples.dim().2 != 3 {
            return Err(FieldError::NotThreeComponents);
        }
        Ok(Self { samples })
    }
    pub fn view(&self) -> ArrayView3<'_, f32> {
        self.samples.view()
    }
}

/// Algorithms are deliberately absent. Explicit Result prevents false "successful" computations.
pub trait HeightFieldKernel {
    fn filter(&self, input: &HeightField, threshold: f32) -> Result<HeightField, FieldError>;
    fn normals(&self, input: &HeightField, spacing: [f32; 2]) -> Result<PositionField, FieldError>;
    fn sample(&self, field: &HeightField, row: f32, col: f32) -> Result<f32, FieldError>;
}

/// Used only to preserve the contract for unimplemented kernels.
pub struct UnimplementedHeightFieldKernel;
impl HeightFieldKernel for UnimplementedHeightFieldKernel {
    fn filter(&self, _: &HeightField, _: f32) -> Result<HeightField, FieldError> {
        Err(FieldError::NotImplemented)
    }
    fn normals(&self, _: &HeightField, _: [f32; 2]) -> Result<PositionField, FieldError> {
        Err(FieldError::NotImplemented)
    }
    fn sample(&self, _: &HeightField, _: f32, _: f32) -> Result<f32, FieldError> {
        Err(FieldError::NotImplemented)
    }
}
