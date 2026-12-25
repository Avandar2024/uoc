//! Resolve objective cards from the selected entity catalog and campaign.
use super::{Reward, UnitType, catalog, invalid, read};
use crate::{ScenarioImportError, ScenarioResult};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};
use uoc_domain::UnitId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetCardReward {
    pub reward_type: String,
    pub asset: String,
}

impl AssetCardReward {
    // PlayCard._REWARD_DATA in game/actions/decompiled_card.py:119–136.
    // The flag selects total stock instead of the per-turn allowance.
    pub fn increment(&self) -> Option<(u32, bool)> {
        match self.reward_type.as_str() {
            "asset_1" => Some((1, false)),
            "uses_1" => Some((1, true)),
            "uses_3" => Some((3, true)),
            _ => None,
        }
    }

    fn from_catalog(card: &str, reward_type: String, asset: String) -> ScenarioResult<Self> {
        let effect = Self { reward_type, asset };
        if effect.asset.trim().is_empty() || effect.increment().is_none() {
            return Err(ScenarioImportError::UnsupportedFormat(format!(
                "objective card {card} has invalid asset effect {}",
                effect.reward_type
            )));
        }
        Ok(effect)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckReward {
    pub card_type: String,
    pub unit: Option<UnitId>,
    pub meta_type: String,
    pub persistent: bool,
    pub recoup: i64,
    pub reward: Option<AssetCardReward>,
    pub secondary_reward: Option<AssetCardReward>,
}

#[derive(Deserialize)]
struct CardType {
    faction: String,
    meta_type: String,
    persistent: bool,
    recoup: i64,
    has_unit: bool,
    theater_asset: Option<String>,
    theater_asset_2: Option<String>,
    reward_2: Option<String>,
    reward: String,
}

#[derive(Deserialize)]
struct CampaignCards {
    card_type_units: Vec<CardUnit>,
}

#[derive(Deserialize)]
struct CardUnit {
    card_type: String,
    unit_id: u32,
}

pub(super) fn resolve_card(
    entity_types: &Path,
    campaign: &Path,
    identities: &BTreeMap<u32, String>,
    player: &str,
    card_type: String,
    unit_id: Option<u32>,
) -> ScenarioResult<Reward> {
    let card: CardType = catalog(entity_types, "cards", &card_type)?;
    // Truck objectives grant transport directly to the objective owner,
    // including captured trucks whose catalog faction differs from the owner.
    if card.meta_type == "truck"
        && card.reward == "truck"
        && !card.has_unit
        && unit_id.is_none()
        && card.theater_asset.is_none()
        && card.reward_2.is_none()
        && card.theater_asset_2.is_none()
    {
        return Ok(Reward::Truck);
    }
    if card.faction != player || card.recoup < 0 || card.meta_type.trim().is_empty() {
        return Err(invalid("invalid objective card catalog entry"));
    }
    let unit = match (card.has_unit, unit_id) {
        (false, None) => None,
        (false, Some(_)) => return Err(invalid("unexpected objective card unit")),
        (true, explicit) => {
            let id = match explicit {
                Some(id) => id,
                None => {
                    read::<CampaignCards>(campaign.join("main.yml"))?
                        .card_type_units
                        .into_iter()
                        .find(|row| row.card_type == card_type)
                        .ok_or_else(|| invalid("missing campaign card unit"))?
                        .unit_id
                }
            };
            let tag = identities
                .get(&id)
                .ok_or_else(|| invalid("unknown campaign card unit"))?;
            let ty: UnitType = catalog(entity_types, "unit_types", tag)?;
            if id == 0 || ty.faction != player {
                return Err(invalid("invalid campaign card unit"));
            }
            Some(UnitId(id))
        }
    };
    let reward = match (card.reward.as_str(), card.theater_asset) {
        // Dedicated actions dispatch on meta_type, never through PlayCard.
        ("immediate", Some(asset)) if !asset.trim().is_empty() => None,
        ("store", None) if matches!(card.meta_type.as_str(), "store" | "power_hq") => None,
        (_, Some(asset)) if !card.has_unit => Some(AssetCardReward::from_catalog(
            &card_type,
            card.reward,
            asset,
        )?),
        _ => {
            return Err(ScenarioImportError::UnsupportedFormat(format!(
                "objective card {card_type} has invalid primary effect"
            )));
        }
    };
    let secondary_reward = match (card.reward_2, card.theater_asset_2) {
        (None, None) => None,
        (Some(kind), Some(asset)) if reward.is_some() => {
            Some(AssetCardReward::from_catalog(&card_type, kind, asset)?)
        }
        _ => {
            return Err(ScenarioImportError::UnsupportedFormat(format!(
                "objective card {card_type} has invalid secondary effect"
            )));
        }
    };
    Ok(Reward::DeckCard(DeckReward {
        card_type,
        unit,
        meta_type: card.meta_type,
        persistent: card.persistent,
        recoup: card.recoup,
        reward,
        secondary_reward,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires installed base card catalog"]
    fn installed_dual_effects_retain_catalog_order() {
        let root = std::path::PathBuf::from(std::env::var_os("UOC_SOURCE_ROOT").unwrap());
        let types = root.join("_packages/base/data/entity_types");
        for (name, expected) in [
            (
                "air_fleet_axis",
                [("air_attack", (1, false)), ("flying_artillery", (1, true))],
            ),
            (
                "air_hq_axis",
                [
                    ("flying_artillery", (1, true)),
                    ("long_range_recon", (3, true)),
                ],
            ),
        ] {
            let Reward::DeckCard(card) = resolve_card(
                &types,
                &root,
                &BTreeMap::new(),
                "axis",
                name.to_owned(),
                None,
            )
            .unwrap() else {
                panic!("expected a deck reward")
            };
            let effects = [card.reward.unwrap(), card.secondary_reward.unwrap()];
            for (effect, (asset, increment)) in effects.iter().zip(expected) {
                assert_eq!(effect.asset, asset);
                assert_eq!(effect.increment(), Some(increment));
            }
        }
    }
}
