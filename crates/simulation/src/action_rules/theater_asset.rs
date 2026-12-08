//! Select the first matching stock entry now, prepare the debit after target checks.
use crate::state::TheaterAssetState;
use crate::transition::{AssetInventory, Change, StatePatch};
use crate::{GameState, RuleRejection, SimulationError};

pub(super) struct AvailableUse<'a> {
    inventory: AssetInventory,
    index: usize,
    asset: &'a TheaterAssetState,
}

pub(super) fn available<'a>(
    state: &'a GameState,
    tag: &str,
    missing: impl FnOnce() -> SimulationError,
) -> Result<AvailableUse<'a>, SimulationError> {
    let faction = state.turn().active_faction;
    let resources = state.battle_resources();
    let (inventory, entries) = match (state.turn().phase_index, resources.cards.as_ref()) {
        (0, Some(cards)) => (AssetInventory::PlayerCards, &cards.player_assets),
        _ => (
            AssetInventory::Faction(faction),
            resources.theater_assets.get(&faction).ok_or_else(missing)?,
        ),
    };
    let (index, asset) = entries
        .iter()
        .enumerate()
        .find(|(_, a)| a.type_tag == tag)
        .filter(|(_, a)| a.to_use > 0)
        .ok_or(RuleRejection::InsufficientResources)?;
    Ok(AvailableUse {
        inventory,
        index,
        asset,
    })
}
impl AvailableUse<'_> {
    pub(super) fn spend(self) -> Result<StatePatch, SimulationError> {
        let mut after = self.asset.clone();
        after.to_use -= 1;
        if let Some(total) = after.uses_total.as_mut() {
            *total = total
                .checked_sub(1)
                .ok_or(SimulationError::InvariantViolation {
                    reason: "available asset exceeds total stock",
                })?;
        }
        Ok(StatePatch::TheaterAsset {
            inventory: self.inventory,
            index: self.index,
            value: Change {
                before: self.asset.clone(),
                after,
            },
        })
    }
}
