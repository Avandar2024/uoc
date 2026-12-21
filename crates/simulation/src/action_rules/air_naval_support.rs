//! Theater support and reconnaissance.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::{GameState, SimulationError};
use uoc_domain::*;

pub(crate) fn action_air_attack(
    s: &GameState,
    c: &IssuedCommand,
    dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::combat::resolve(s, c, None, None, *dfe_id)
}

pub(crate) fn action_saturation_strike(
    s: &GameState,
    c: &IssuedCommand,
    dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::combat::resolve(s, c, None, None, *dfe_id)
}

pub(crate) fn action_flying_artillery(
    s: &GameState,
    c: &IssuedCommand,
    dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::combat::resolve(s, c, None, None, *dfe_id)
}

pub(crate) fn action_naval_bombardment(
    s: &GameState,
    c: &IssuedCommand,
    dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::combat::resolve(s, c, None, None, *dfe_id)
}

pub(crate) fn action_precision_bombing(
    s: &GameState,
    c: &IssuedCommand,
    uv: &Option<HexId>,
    uvt: &Option<LegacyUvt>,
) -> Result<ProposedAction, SimulationError> {
    let asset = super::theater_asset::available(s, "precision_bombing", || {
        SimulationError::MissingActionInputs(c.action().kind())
    })?;
    let mut result = super::cards::sabotage(s, c, *uv, uvt.as_ref(), None)?;
    result.delta.patches.push(asset.spend()?);
    Ok(result)
}

/// `Game.action_long_range_recon(self, uv)`, decompiled_game.py:1001.
pub(crate) fn action_long_range_recon(
    state: &GameState,
    _command: &IssuedCommand,
    uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    use crate::RuleRejection;
    use crate::transition::{Change, StatePatch};
    let faction = state.turn().active_faction;
    let asset = super::theater_asset::available(state, "long_range_recon", || {
        SimulationError::UnsupportedAction("missing theater asset inventory".into())
    })?;
    let grid = state
        .recon_grid
        .ok_or_else(|| SimulationError::UnsupportedAction("missing recon raster".into()))?;
    let neighbors = grid
        .neighbors(*uv)
        .map_err(|_| RuleRejection::InvalidReconPosition)?;
    let fog = state
        .visibility
        .hidden_hexes
        .get(&faction)
        .ok_or_else(|| SimulationError::UnsupportedAction("missing faction fog".into()))?;
    let mut candidates = neighbors
        .into_iter()
        .flatten()
        .chain(std::iter::once(*uv))
        .filter(|h| {
            fog.contains(h)
                && state.playable_hexes.contains(h)
                && state.map().land_sea(*h) == Some(uoc_spatial::LandSea::Land)
        })
        .peekable();
    if candidates.peek().is_none() {
        return Err(RuleRejection::InvalidReconPosition.into());
    }
    let mut p = super::propose_patches(
        state,
        vec![asset.spend()?],
        vec![DomainEvent::VisibilityChanged { faction }],
    )?;
    let pos = state.visibility.intel_positions.get(&faction);
    let marks = state.visibility.intel_markers.get(&faction);
    let mut new_pos = pos.cloned().unwrap_or_default();
    let mut new_marks = marks.cloned().unwrap_or_default();
    for h in candidates {
        if new_pos.contains(&h) || new_marks.contains(&h) {
            continue;
        }
        if state.units.values().any(|u| u.at == Some(h)) {
            new_marks.insert(h);
        } else {
            new_pos.insert(h);
        }
    }
    if !new_pos.is_empty() && pos != Some(&new_pos) {
        p.delta.patches.push(StatePatch::IntelPositions {
            faction,
            value: Change {
                before: pos.cloned(),
                after: Some(new_pos),
            },
        });
    }
    if !new_marks.is_empty() && marks != Some(&new_marks) {
        p.delta.patches.push(StatePatch::IntelMarkers {
            faction,
            value: Change {
                before: marks.cloned(),
                after: Some(new_marks),
            },
        });
    }
    Ok(p)
}
