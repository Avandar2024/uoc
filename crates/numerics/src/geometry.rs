//! View-side / asset-build geometry only. Use Bevy's glam types in render hot loops.
pub use crate::error::GeometryError;
use nalgebra::{Point2, Point3, Vector2, Vector3, Matrix4};

pub type MapPoint = Point2<f32>;
pub type WorldPoint = Point3<f32>;
pub type MapVector = Vector2<f32>;
pub type WorldVector = Vector3<f32>;
pub type TransformMatrix = Matrix4<f32>;



pub trait MapGeometry {
    fn map_to_world(&self, point: MapPoint, height: f32) -> Result<WorldPoint, GeometryError>;
    fn world_to_map(&self, point: WorldPoint) -> Result<MapPoint, GeometryError>;
}
