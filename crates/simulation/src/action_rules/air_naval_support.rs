//! Air combat requires verified odds/loss tables, RNG draws, and straggler data.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::{GameState, SimulationError};
use uoc_domain::*;
pub(crate) fn action_air_attack(_s:&GameState,_c:&IssuedCommand,_d:&UnitId)->Result<ProposedAction,SimulationError>{Err(SimulationError::NotImplemented("action_air_attack"))}
pub(crate) fn action_saturation_strike(_s:&GameState,_c:&IssuedCommand,_d:&UnitId)->Result<ProposedAction,SimulationError>{Err(SimulationError::NotImplemented("action_saturation_strike"))}
pub(crate) fn action_flying_artillery(_s:&GameState,_c:&IssuedCommand,_d:&UnitId)->Result<ProposedAction,SimulationError>{Err(SimulationError::NotImplemented("action_flying_artillery"))}
pub(crate) fn action_precision_bombing(_s:&GameState,_c:&IssuedCommand,_uv:&Option<HexId>,_uvt:&Option<LegacyUvt>)->Result<ProposedAction,SimulationError>{Err(SimulationError::NotImplemented("action_precision_bombing"))}
pub(crate) fn action_naval_bombardment(_s:&GameState,_c:&IssuedCommand,_d:&UnitId)->Result<ProposedAction,SimulationError>{Err(SimulationError::NotImplemented("action_naval_bombardment"))}
pub(crate) fn action_long_range_recon(_s:&GameState,_c:&IssuedCommand,_uv:&HexId)->Result<ProposedAction,SimulationError>{Err(SimulationError::NotImplemented("action_long_range_recon"))}
