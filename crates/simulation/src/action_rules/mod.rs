//! Per-domain rule preparation. Each stub fails until rules are verified from fixtures.
//! No module in here commits patches; only rules::commit has that authority.
pub(crate) mod air_naval_support;
pub(crate) mod cards;
pub(crate) mod combat;
pub(crate) mod deployment;
pub(crate) mod force_pool;
pub(crate) mod headquarters;
pub(crate) mod infrastructure;
pub(crate) mod lifecycle;
mod hq_recovery;
mod objectives;
pub(crate) mod logistics;
pub(crate) mod movement;
mod recovery;
pub(crate) mod reinforcements;
mod theater_asset;
mod unit_supply;

fn propose_patches(
    state: &crate::GameState,
    patches: Vec<crate::transition::StatePatch>,
    events: Vec<uoc_domain::DomainEvent>,
) -> Result<crate::rules::ProposedAction, crate::SimulationError> {
    Ok(crate::rules::ProposedAction {
        delta: crate::transition::StateDelta {
            before_revision: state.revision(),
            after_revision: state
                .revision()
                .checked_add(1)
                .ok_or(crate::SimulationError::RevisionOverflow)?,
            patches,
        },
        events,
        history: crate::rules::HistoryEffect::Record,
    })
}

// gamelike.py:270–274, unit.py:81–89. Suppressed steps still count.
fn living_unit(
    state: &crate::GameState,
    id: uoc_domain::UnitId,
) -> Result<&crate::UnitState, crate::RuleRejection> {
    state
        .units()
        .get(&id)
        .filter(|u| i64::from(u.active_steps) + i64::from(u.suppressed_steps) != 0)
        .ok_or(crate::RuleRejection::UnknownUnit(id))
}
mod orders;
