//! Transaction checks for direct rule tests and player-seat submissions.
use crate::rules::{LegacyRulesUnderReconstruction, execute_with};
use crate::transition::{StatePatch, apply_delta, undo_delta};
use crate::{GameState, IssuedCommand, SimulationError, SimulationSession, StateDelta, Transition};
use uoc_domain::{ActionActor, ActionIntent, FactionId, GameAction};

/// Exercise the real player seat, including the caller's choice of revision.
#[track_caller]
pub(crate) fn player_step(
    s: &mut SimulationSession,
    faction: FactionId,
    intent: ActionIntent,
) -> (GameState, Transition) {
    let before = s.state_for_tests().clone();
    let t = s.player_seat(faction).submit(intent.clone()).unwrap();
    assert_eq!(t.command().expected_revision(), intent.expected_revision());
    assert_commit(&before, s.state_for_tests(), &t, faction, intent.action());
    (before, t)
}

#[track_caller]
pub(crate) fn player_failure(
    s: &mut SimulationSession,
    faction: FactionId,
    intent: ActionIntent,
) -> SimulationError {
    let before = s.state_for_tests().clone();
    let error = s.player_seat(faction).submit(intent).unwrap_err();
    assert_eq!(s.state_for_tests(), &before);
    error
}

pub(crate) fn submit(s: &mut GameState, action: GameAction) -> Result<Transition, SimulationError> {
    let actor = ActionActor::Human(s.turn().active_faction);
    let cmd = IssuedCommand::for_tests(s.revision(), actor, action);
    execute_with(s, cmd, &LegacyRulesUnderReconstruction)
}

#[track_caller]
pub(crate) fn assert_failure(s: &mut GameState, action: GameAction, error: SimulationError) {
    let before = s.clone();
    assert_eq!(submit(s, action), Err(error));
    assert_eq!(*s, before);
}

/// Nested calls undo in reverse order, checking each intermediate snapshot.
#[track_caller]
pub(crate) fn round_trip(
    s: &mut GameState,
    action: GameAction,
    check: impl FnOnce(&mut GameState, &Transition, &GameState),
) {
    let (before, transition) = checked_step(s, action);
    check(s, &transition, &before);
    undo_step(s, &before, &transition);
}

/// For variable-length sequences, retain each checkpoint until the last action.
#[track_caller]
pub(crate) fn checked_step(s: &mut GameState, action: GameAction) -> (GameState, Transition) {
    let before = s.clone();
    let t = submit(s, action.clone()).unwrap();
    assert_commit(&before, s, &t, before.turn().active_faction, &action);
    (before, t)
}

#[track_caller]
fn assert_commit(
    before: &GameState,
    after: &GameState,
    transition: &Transition,
    faction: FactionId,
    action: &GameAction,
) {
    let command = transition.command();
    assert_eq!(faction, before.turn().active_faction);
    assert_eq!(command.expected_revision(), before.revision());
    assert_eq!(command.actor(), &ActionActor::Human(faction));
    assert_eq!(command.action(), action);
    assert_eq!(transition.delta().before_revision(), before.revision());
    assert_eq!(transition.delta().after_revision(), after.revision());
    assert_eq!(after.revision(), before.revision() + 1);
    let ordinal = before.turn().action_ordinal;
    assert_eq!(after.turn().action_ordinal, ordinal + 1);

    let mut rng = before.rng();
    for (from, to) in transition.rng_changes() {
        assert_eq!(from, rng);
        rng = to;
    }
    assert_eq!(after.rng(), rng);

    // A timed EndGame settles the final phase through EndTurn. Ordinary
    // EndGame and Surrender record their commands even though play ends.
    if matches!(action, GameAction::EndTurn | GameAction::DeploymentEnd)
        || (matches!(action, GameAction::EndGame) && !before.battle_resources().goals.is_empty())
    {
        assert!(after.action_history().is_empty());
        return;
    }
    let (record, previous) = after
        .action_history()
        .split_last()
        .expect("missing action record");
    assert_eq!(previous, before.action_history());
    assert_eq!(record.ordinal(), ordinal);
    assert_eq!(record.actor(), command.actor());
    assert_eq!(record.action(), action);
}

/// Keep the submitted transition available for deterministic resubmission.
#[track_caller]
pub(crate) fn undo_step(s: &mut GameState, before: &GameState, t: &Transition) {
    undo_delta(s, t.delta()).unwrap();
    assert_eq!(s, before);
}

/// A conflicting post-commit edit must survive a rejected undo intact.
#[track_caller]
pub(crate) fn assert_undo_failure(s: &mut GameState, t: &Transition, error: SimulationError) {
    let divergent = s.clone();
    assert_eq!(undo_delta(s, t.delta()), Err(error));
    assert_eq!(*s, divergent);
}

#[track_caller]
pub(crate) fn undo_all(s: &mut GameState, steps: impl AsRef<[(GameState, Transition)]>) {
    for (before, t) in steps.as_ref().iter().rev() {
        undo_step(s, before, t);
    }
}

/// Isolated patch producers bypass command history. Rebuilding after undo
/// must yield the same ordered edits, including intermediate RNG changes.
#[track_caller]
pub(crate) fn round_trip_patches(
    state: &mut GameState,
    prepare: impl Fn(&GameState) -> Vec<StatePatch>,
    check: impl FnOnce(&GameState, &GameState),
) {
    let before = state.clone();
    let delta = StateDelta {
        before_revision: before.revision(),
        after_revision: before.revision() + 1,
        patches: prepare(state),
    };
    assert_eq!(*state, before);
    apply_delta(state, &delta).unwrap();
    assert_eq!(state.revision(), delta.after_revision());
    check(state, &before);
    undo_delta(state, &delta).unwrap();
    assert_eq!(*state, before);
    assert_eq!(prepare(state), delta.patches);
}

/// Each row runs against the same state; a rejection must not change it.
macro_rules! rejections {
    ($state:expr; $($action:expr => $error:expr),+ $(,)?) => {{
        let state: &mut $crate::GameState = $state;
        $($crate::test_support::assert_failure(state, $action, $error.into());)+
    }};
}
pub(crate) use rejections;
