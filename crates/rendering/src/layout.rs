//! Only presentation-approved static spatial information reaches this crate.
//! Never accept `GameState`, dynamic ownership, hidden unit coordinates or route costs.
use crate::RenderingError;
use bevy::prelude::*;
use std::collections::BTreeMap;
use uoc_domain::HexId;

/// Explicit layout input: **NOT** inferred from HexId or unverified legacy UV.
/// An application-level loader must validate the map coordinate convention first.
#[derive(Resource, Clone, Debug, Default)]
pub struct RenderSpatialLayout {
    positions: BTreeMap<HexId, Vec3>,
}
impl RenderSpatialLayout {
    pub fn from_positions(
        positions: impl IntoIterator<Item = (HexId, Vec3)>,
    ) -> Result<Self, RenderingError> {
        let mut result = BTreeMap::new();
        for (id, position) in positions {
            if !position.is_finite() {
                return Err(RenderingError::NonFinitePosition);
            }
            if result.insert(id, position).is_some() {
                return Err(RenderingError::DuplicateHex);
            }
        }
        Ok(Self { positions: result })
    }

    pub fn position(&self, id: HexId) -> Option<Vec3> {
        self.positions.get(&id).copied()
    }

    pub fn len(&self) -> usize {
        self.positions.len()
    }
    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_duplicate_or_non_finite_input() {
        let id = HexId(1);
        assert!(matches!(
            RenderSpatialLayout::from_positions([(id, Vec3::ZERO), (id, Vec3::X)]),
            Err(RenderingError::DuplicateHex)
        ));
        assert!(matches!(
            RenderSpatialLayout::from_positions([(id, Vec3::new(f32::NAN, 0., 0.))]),
            Err(RenderingError::NonFinitePosition)
        ));
    }
    #[test]
    fn positions_are_explicit_not_derived_from_ids() {
        let p = Vec3::new(7., 2., -4.);
        let layout = RenderSpatialLayout::from_positions([(HexId(300), p)]).unwrap();
        assert_eq!(layout.position(HexId(300)), Some(p));
        assert_eq!(layout.position(HexId(299)), None);
    }
}
