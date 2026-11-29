//! Import selected scenario ownership and playable arrays using an explicit grid.
//!
//! `state/gamelike/decompiled_gamelike.py:72-93,959` uses turn-sequence indices
//! for ownership and fills initially unspecified ownership with 255.
//! `state/game/decompiled_route_positions.py:8-11` restricts own routing to
//! positionable cells owned by the requested phase. This module imports the
//! initial arrays only; runtime changes remain simulation state.
use crate::ScenarioImportError;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};
use uoc_domain::{FactionId, HexId};
use uoc_spatial::legacy_grid::{LegacyControlGrid, LegacyGrid, LegacyUv};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitialControl {
    pub playable_hexes: BTreeSet<HexId>,
    pub ownership: BTreeMap<HexId, Option<FactionId>>,
}

impl InitialControl {
    /// `turn_sequence` is explicit; ownership bytes are phase indices, not
    /// faction IDs. All decoded cells are preserved, including unowned cells.
    /// Input NPZ archives must be trusted local files (no predecode size cap).
    pub fn read_npz(
        grid: LegacyGrid,
        turn_sequence: &[FactionId],
        playable: impl Read + Seek,
        owner: impl Read + Seek,
    ) -> Result<Self, ScenarioImportError> {
        if turn_sequence.len() != 2 || turn_sequence[0] == turn_sequence[1] {
            return Err(ScenarioImportError::InvalidData {
                reason: "invalid ownership turn sequence",
            });
        }
        let arrays = LegacyControlGrid::read_npz(grid, playable, owner)?;
        let (width, height) = grid.shape();
        let mut playable_hexes = BTreeSet::new();
        let mut ownership = BTreeMap::new();
        for u in 0..width {
            for v in 0..height {
                let id = grid.id(LegacyUv { u, v })?;
                let (playable, phase) = arrays.sample(id)?;
                let faction = if phase == u8::MAX {
                    None
                } else {
                    Some(*turn_sequence.get(usize::from(phase)).ok_or(
                        ScenarioImportError::InvalidData {
                            reason: "unknown ownership phase",
                        },
                    )?)
                };
                if playable {
                    playable_hexes.insert(id);
                }
                ownership.insert(id, faction);
            }
        }
        Ok(Self {
            playable_hexes,
            ownership,
        })
    }

    /// Install only after checking that this control data describes exactly the
    /// scenario map and its factions. Rejection leaves the document unchanged.
    pub fn apply_to(
        self,
        scenario: &mut crate::ScenarioDefinition,
    ) -> Result<(), ScenarioImportError> {
        if self.playable_hexes.is_empty()
            || self.ownership.len() != scenario.map.len()
            || self.ownership.keys().any(|hex| !scenario.map.has_hex(*hex))
            || self
                .playable_hexes
                .iter()
                .any(|hex| !scenario.map.has_hex(*hex))
            || self
                .ownership
                .values()
                .flatten()
                .any(|f| !scenario.turn_sequence.contains(f))
        {
            return Err(ScenarioImportError::InvalidData {
                reason: "control data does not match scenario map or factions",
            });
        }
        scenario.playable_hexes = self.playable_hexes;
        scenario.initial_ownership = self.ownership;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    #[test]
    fn apply_rejects_mismatched_data_without_mutating_scenario() {
        let mut scenario = crate::fixtures::synthetic_duel();
        let before = scenario.clone();
        let mut ownership = scenario.initial_ownership.clone();
        ownership.insert(HexId(u32::MAX), Some(FactionId(1)));
        let bad = InitialControl {
            playable_hexes: scenario.playable_hexes.clone(),
            ownership,
        };
        assert!(bad.apply_to(&mut scenario).is_err());
        assert_eq!(scenario, before);
        let ownership = scenario
            .map
            .cells()
            .keys()
            .map(|id| (*id, Some(FactionId(1))))
            .collect();
        let good = InitialControl {
            playable_hexes: scenario.playable_hexes.clone(),
            ownership,
        };
        good.apply_to(&mut scenario).unwrap();
        assert_eq!(scenario.initial_ownership.len(), scenario.map.len());
        assert!(
            scenario
                .initial_ownership
                .values()
                .all(|f| *f == Some(FactionId(1)))
        );
    }
    #[test]
    #[ignore = "requires UOC_SCENARIO_DIR for installed tutorial_5"]
    fn installed_initial_control_loads_both_phase_owners() {
        let dir =
            PathBuf::from(std::env::var_os("UOC_SCENARIO_DIR").expect("set UOC_SCENARIO_DIR"));
        let grid = LegacyGrid::new(80, 69, 1_000_000).unwrap();
        let control = InitialControl::read_npz(
            grid,
            &[FactionId(11), FactionId(22)],
            std::fs::File::open(dir.join("playable.npz")).unwrap(),
            std::fs::File::open(dir.join("own.npz")).unwrap(),
        )
        .unwrap();
        assert!(!control.playable_hexes.is_empty());
        assert_eq!(control.ownership.len(), 80 * 69);
        assert!(
            control
                .ownership
                .values()
                .any(|x| *x == Some(FactionId(11)))
        );
        assert!(
            control
                .ownership
                .values()
                .any(|x| *x == Some(FactionId(22)))
        );
        assert!(control.ownership.values().any(Option::is_none));
    }
}
