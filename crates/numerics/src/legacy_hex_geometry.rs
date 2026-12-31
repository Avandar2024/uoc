//! Coordinate geometry for explicitly selected legacy map metadata.
//! Source: `tools/map/decompiled_hexmap.py:17-25,135-163,190-205,345-361`.
//! This is asset-import geometry, not a gameplay distance or movement rule.
use std::f64::consts::PI;
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum LegacyGeometryError {
    #[error("invalid legacy map dimensions or radius")]
    InvalidMap,
    #[error("map coordinate is non-finite or outside the legacy map")]
    InvalidCoordinate,
}

#[derive(Clone, Copy, Debug)]
pub struct LegacyHexGeometry {
    width: usize,
    height: usize,
    radius: f64,
}

impl LegacyHexGeometry {
    pub fn new(width: usize, height: usize, radius: f64) -> Result<Self, LegacyGeometryError> {
        // Integer coordinates must remain exactly representable as f64.
        if width == 0
            || height == 0
            || width > u32::MAX as usize
            || height > u32::MAX as usize
            || !radius.is_finite()
            || radius <= 0.0
        {
            return Err(LegacyGeometryError::InvalidMap);
        }
        let result = Self {
            width,
            height,
            radius,
        };
        if !result.max_x().is_finite() || !result.max_y().is_finite() {
            return Err(LegacyGeometryError::InvalidMap);
        }
        Ok(result)
    }
    fn hex_height(self) -> f64 {
        self.radius * 3f64.sqrt()
    }
    fn max_x(self) -> f64 {
        1.5 * self.radius * (self.width - 1) as f64 + self.radius
    }
    fn max_y(self) -> f64 {
        self.hex_height() * ((self.height - 1) as f64 + 0.5)
    }
    /// Returns legal integer UV indices; boundary points resolving outside the
    /// stored grid are rejected. NaN, infinities and negative pixels are errors.
    pub fn cell(self, point: [f64; 2]) -> Result<(usize, usize), LegacyGeometryError> {
        let [x, y] = point;
        if !x.is_finite()
            || !y.is_finite()
            || x < 0.0
            || y < 0.0
            || x > self.max_x()
            || y > self.max_y()
        {
            return Err(LegacyGeometryError::InvalidCoordinate);
        }
        let stripe = 1.5 * self.radius;
        let u = (x / stripe).floor() as usize;
        let xr = x - u as f64 * stripe;
        let height = self.hex_height();
        let even_column = u.is_multiple_of(2);
        let shifted_y = y + if even_column { height / 2.0 } else { 0.0 };
        let v = (shifted_y / height).floor() as usize;
        let yr = shifted_y - v as f64 * height;
        let mut result = (u, v);
        if xr > self.radius {
            let dx = xr - self.radius;
            if yr < height / 2.0 && 3f64.sqrt() * dx > yr {
                result.0 = u
                    .checked_add(1)
                    .ok_or(LegacyGeometryError::InvalidCoordinate)?;
                if even_column {
                    result.1 = v
                        .checked_sub(1)
                        .ok_or(LegacyGeometryError::InvalidCoordinate)?;
                }
            } else if yr >= height / 2.0 && 3f64.sqrt() * dx > height - yr {
                result.0 = u
                    .checked_add(1)
                    .ok_or(LegacyGeometryError::InvalidCoordinate)?;
                if !even_column {
                    result.1 = v
                        .checked_add(1)
                        .ok_or(LegacyGeometryError::InvalidCoordinate)?;
                }
            }
        }
        if result.0 >= self.width || result.1 >= self.height {
            return Err(LegacyGeometryError::InvalidCoordinate);
        }
        Ok(result)
    }
    /// Source-ordered nearest side; equal distances retain the first side.
    pub fn cell_and_side(
        self,
        point: [f64; 2],
    ) -> Result<(usize, usize, usize), LegacyGeometryError> {
        let (u, v) = self.cell(point)?;
        let cx = self.radius * (0.5 + 1.5 * u as f64);
        let cy = self.hex_height() * (v as f64 + if u.is_multiple_of(2) { 0.0 } else { 0.5 });
        let (x, y) = (point[0] - cx, point[1] - cy);
        let mut best_side = 0;
        let mut best_distance = f64::INFINITY;
        for side in 0..6 {
            let angle = (2.0 - side as f64) * PI / 3.0 - PI / 6.0;
            let dx = x - self.radius * angle.cos();
            let dy = y + self.radius * angle.sin();
            let distance = dx * dx + dy * dy;
            if distance < best_distance {
                best_distance = distance;
                best_side = side;
            }
        }
        Ok((u, v, best_side))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_corners_resolve_the_row_using_the_origin_column() {
        let grid = LegacyHexGeometry::new(4, 3, 1.0).unwrap();
        let h = 3f64.sqrt();
        // Cross the sloped sides on both sides of the row boundary.
        for (x, y, from, to) in [
            (1.0, 3.0 / 8.0, (0, 0), (1, 0)),
            (1.0, 5.0 / 8.0, (0, 1), (1, 0)),
            (2.5, 1.0 / 8.0, (1, 0), (2, 0)),
            (2.5, 7.0 / 8.0, (1, 0), (2, 1)),
        ] {
            assert_eq!(grid.cell([x, y * h]), Ok(from));
            assert_eq!(grid.cell([x + 0.25, y * h]), Ok(to));
        }
    }

    #[test]
    fn centers_and_side_midpoints_map_in_source_direction_order() {
        let g = LegacyHexGeometry::new(5, 5, 1.0).unwrap();
        for u in 1..4 {
            for v in 1..4 {
                let cx = 0.5 + 1.5 * u as f64;
                let cy = 3f64.sqrt() * (v as f64 + if u % 2 == 1 { 0.5 } else { 0.0 });
                assert_eq!(g.cell([cx, cy]).unwrap(), (u, v));
                for side in 0..6 {
                    let angle = (2.0 - side as f64) * PI / 3.0 - PI / 6.0;
                    let p = [cx + 0.4 * angle.cos(), cy - 0.4 * angle.sin()];
                    assert_eq!(g.cell_and_side(p).unwrap(), (u, v, side));
                }
            }
        }
        assert!(g.cell([f64::NAN, 1.0]).is_err());
        assert!(g.cell([-0.1, 1.0]).is_err());
        assert!(LegacyHexGeometry::new(1, 1, 0.0).is_err());
    }
}
