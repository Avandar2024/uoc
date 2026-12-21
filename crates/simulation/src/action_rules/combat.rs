//! Combat resolution is intentionally fail-closed pending authoritative state inputs.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::{GameState, SimulationError};
use uoc_domain::*;

pub(crate) fn action_combat(_s:&GameState,_c:&IssuedCommand,_a:&UnitId,_d:&UnitId)->Result<ProposedAction,SimulationError>{Err(SimulationError::NotImplemented("action_combat"))}
pub(crate) fn action_assault_crossing(_s:&GameState,_c:&IssuedCommand,_h:&HqId,_a:&UnitId,_d:&UnitId)->Result<ProposedAction,SimulationError>{Err(SimulationError::NotImplemented("action_assault_crossing"))}
pub(crate) fn action_pindown(_s:&GameState,_c:&IssuedCommand,_h:&HqId,_a:&UnitId,_d:&UnitId)->Result<ProposedAction,SimulationError>{Err(SimulationError::NotImplemented("action_pindown"))}
pub(crate) fn action_set_piece_attack(_s:&GameState,_c:&IssuedCommand,_h:&HqId,_a:&UnitId,_d:&UnitId)->Result<ProposedAction,SimulationError>{Err(SimulationError::NotImplemented("action_set_piece_attack"))}
pub(crate) fn action_suppressive_fire(_s:&GameState,_c:&IssuedCommand,_h:&HqId,_a:&UnitId,_d:&UnitId)->Result<ProposedAction,SimulationError>{Err(SimulationError::NotImplemented("action_suppressive_fire"))}
pub(crate) fn action_naval_assault(_s:&GameState,_c:&IssuedCommand,_a:&UnitId,_d:&UnitId)->Result<ProposedAction,SimulationError>{Err(SimulationError::NotImplemented("action_naval_assault"))}
