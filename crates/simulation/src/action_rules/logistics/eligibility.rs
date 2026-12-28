//! Check targets against the pre-command network in action-specific order.
use super::{hub_has_direct_source, unique_hub_at};
use crate::balance::TRUCKS;
use crate::{GameState, RuleRejection, SimulationError};
use uoc_domain::{ActionKind, HexId};

// is_uv_positionable = playable && !sea (decompiled_gamelike.py:900–901).
// Returns true only if positionability AND absence of stragglers are known.
fn check_truck_site(state: &GameState, hex: HexId) -> Result<bool, RuleRejection> {
    let terrain = state.map().land_sea(hex);
    let playable = state.playable_hexes.contains(&hex);
    if terrain == Some(uoc_spatial::LandSea::Sea)
        || (state.map().has_hex(hex) && !state.playable_hexes.is_empty() && !playable)
    {
        return Err(RuleRejection::TruckPositionNotPositionable);
    }
    if !playable || terrain != Some(uoc_spatial::LandSea::Land) {
        return Ok(false);
    }
    // gamelike.py:373–374: membership, independent of faction or step count.
    if state.stragglers().contains_key(&hex) {
        return Err(RuleRejection::TruckPositionHasStragglers);
    }
    Ok(state.stragglers_complete)
}

// The source orders ownership, terrain and capacity differently for each
// operation. Keep those priorities explicit while sharing the predicates.
#[derive(Clone, Copy)]
pub(super) enum TruckOperation {
    Deploy,
    Reorganize,
    Allocate,
    Withdraw,
}

impl TruckOperation {
    pub(super) fn target<'a>(
        self,
        state: &'a GameState,
        snapshot: &mut Option<crate::supply_search::HubSites>,
        hex: HexId,
    ) -> Result<Option<&'a crate::SupplyHubState>, SimulationError> {
        use TruckOperation::*;
        let missing = || {
            SimulationError::MissingActionInputs(match self {
                Deploy => ActionKind::DeployTruck,
                Reorganize => ActionKind::ReorganizeTruck,
                Allocate | Withdraw => ActionKind::SetTrucks,
            })
        };
        let actor = state.turn().active_faction;
        let owned = || match state.ownership().hex_owner.get(&hex) {
            Some(Some(owner)) if *owner == actor => Ok(()),
            Some(_) => Err(RuleRejection::TruckPositionNotOwned.into()),
            None => Err(missing()),
        };
        let site = || match check_truck_site(state, hex)? {
            true => Ok(()),
            false => Err(missing()),
        };
        let existing = || match unique_hub_at(state, hex)? {
            Some(h) => Ok(h),
            None if state.supply_hubs_complete => Err(RuleRejection::NoSupplyHub.into()),
            None => Err(missing()),
        };
        match self {
            Reorganize => {
                let hub = existing()?;
                owned()?;
                return Ok(Some(hub));
            }
            Withdraw => {
                owned()?;
                return existing().map(Some);
            }
            Deploy => {
                site()?;
                owned()?;
            }
            Allocate => {
                owned()?;
                site()?;
            }
        }

        let Some(h) = unique_hub_at(state, hex)? else {
            use uoc_scenario::terrain_supply::TerrainRelief;
            if !state.supply_hubs_complete {
                return Err(missing());
            }
            if state
                .prepositioned_assets
                .values()
                .any(|asset| asset.at == Some(hex))
                || matches!(
                    state.relief.get(&hex),
                    Some(TerrainRelief::Alpine | TerrainRelief::Mountain)
                )
            {
                return Err(RuleRejection::TruckPositionNotSupplied.into());
            }
            if !state.assets_complete || !state.relief.contains_key(&hex) {
                return Err(missing());
            }
            let routes = state.hub_routes.as_ref().ok_or_else(&missing)?;
            let sites = match snapshot {
                Some(s) => s,
                None => snapshot.insert(routes.sites(state)?),
            };
            if !sites.reaches(state, routes, hex)? {
                return Err(RuleRejection::TruckPositionNotSupplied.into());
            }
            return Ok(None);
        };
        if h.trucks >= i32::from(TRUCKS.capacity) {
            return Err(match self {
                Deploy => RuleRejection::SupplyHubFull,
                _ => RuleRejection::TruckPositionNotSupplied,
            }
            .into());
        }
        if h.faction != actor {
            return Err(RuleRejection::TruckPositionNotSupplied.into());
        }
        // router_supply.py:231–247: existing hubs use live connectivity.
        // Cache only for this command, never across a commit or undo.
        if let Some(routes) = &state.hub_routes {
            let sites = match snapshot {
                Some(ids) => ids,
                None => snapshot.insert(routes.sites(state)?),
            };
            if !sites.connected.contains(&h.id) {
                return Err(RuleRejection::TruckPositionNotSupplied.into());
            }
        } else if !hub_has_direct_source(state, h) {
            return Err(missing());
        }
        Ok(Some(h))
    }
}
