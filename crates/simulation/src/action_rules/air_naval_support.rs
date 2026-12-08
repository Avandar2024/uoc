//! AirAndNavalSupport domain: source-informed API signatures; no game rule implementations.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::{GameState, SimulationError};
use uoc_domain::*;

/// `Game.action_air_attack(self, dfe_id)`, decompiled_game.py:983.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_air_attack(
    _state: &GameState,
    _command: &IssuedCommand,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_air_attack"))
}

/// `Game.action_saturation_strike(self, dfe_id)`, decompiled_game.py:986.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_saturation_strike(
    _state: &GameState,
    _command: &IssuedCommand,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_saturation_strike"))
}

/// `Game.action_flying_artillery(self, dfe_id)`, decompiled_game.py:989.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_flying_artillery(
    _state: &GameState,
    _command: &IssuedCommand,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_flying_artillery"))
}

/// `Game.action_precision_bombing(self, uv=None, uvt=None)`, decompiled_game.py:992.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_precision_bombing(
    _state: &GameState,
    _command: &IssuedCommand,
    _uv: &Option<HexId>,
    _uvt: &Option<LegacyUvt>,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_precision_bombing"))
}

/// `Game.action_naval_bombardment(self, dfe_id)`, decompiled_game.py:995.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_naval_bombardment(
    _state: &GameState,
    _command: &IssuedCommand,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_naval_bombardment"))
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
