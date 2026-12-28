//! Declared scenario sources, not the phase's active routing seeds.
use crate::ScenarioImportError;
use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroU32,
};
use uoc_domain::{FactionId, HexId, SupplySourceId};
use uoc_spatial::legacy_grid::{LegacyGrid, LegacyUv};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Rail,
    Truck,
    Port,
    Ship,
    Air,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitialSupplySource {
    pub at: HexId,
    pub faction: FactionId,
    pub kind: SourceKind,
    pub value: u8,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    id: NonZeroU32,
    uv: [usize; 2],
    faction: String,
    #[serde(rename = "type")]
    kind: SourceKind,
    #[serde(default = "crate::full_supply_value")]
    value: u8,
}

pub(crate) fn decode(
    yaml: &str,
    grid: LegacyGrid,
    factions: &BTreeMap<String, FactionId>,
) -> Result<Vec<(SupplySourceId, InitialSupplySource)>, ScenarioImportError> {
    let mut sources = Vec::new();
    let mut ids = BTreeSet::new();
    for r in serde_yaml_ng::from_str::<Vec<Record>>(yaml)? {
        if !crate::valid_supply_value(r.value) {
            return Err(ScenarioImportError::InvalidData {
                reason: "invalid supply source value",
            });
        }
        let [u, v] = r.uv;
        let item = InitialSupplySource {
            at: grid.id(LegacyUv { u, v })?,
            faction: *factions
                .get(&r.faction)
                .ok_or(ScenarioImportError::InvalidData {
                    reason: "unknown supply source faction",
                })?,
            kind: r.kind,
            value: r.value,
        };
        let id = SupplySourceId(r.id.get());
        if !ids.insert(id) {
            return Err(ScenarioImportError::InvalidData {
                reason: "duplicate supply source id",
            });
        }
        sources.push((id, item));
    }
    Ok(sources)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_sources_validate_without_assuming_one_per_cell() {
        let grid = LegacyGrid::new(2, 2, 4).unwrap();
        let parse =
            |records: &str| decode(records, grid, &BTreeMap::from([("a".into(), FactionId(7))]));
        let row = "{id: 1, uv: [0,1], faction: a, type: rail}";
        let same_cell = parse(&format!("[{},{row}]", row.replace("id: 1", "id: 2"))).unwrap();
        assert_eq!(same_cell.len(), 2);
        assert_eq!(same_cell[0].0, SupplySourceId(2));
        assert_eq!(same_cell[1].0, SupplySourceId(1));
        assert_eq!(same_cell[1].1.value, 100);
        for invalid in [
            format!("[{row},{row}]"),
            format!("[{}]", row.replace("rail", "null")),
            format!("[{}]", row.replace("rail", "truck, value: 101")),
            format!("[{}]", row.replace("[0,1]", "[2,0]")),
            format!("[{}]", row.replace("faction: a", "faction: b")),
        ] {
            assert!(parse(&invalid).is_err(), "{invalid}");
        }
    }
}
