//! Transaction checks for direct rule tests and player-seat submissions.
use crate::rules::{LegacyRulesUnderReconstruction, execute_with};
use crate::{GameState, IssuedCommand, SimulationError, Transition};
use uoc_domain::{ActionActor, GameAction};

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
    undo_all(s, [(before, transition)]);
}

/// For variable-length sequences, retain each checkpoint until the last action.
#[track_caller]
pub(crate) fn checked_step(s: &mut GameState, action: GameAction) -> (GameState, Transition) {
    let before = s.clone();
    let t = submit(s, action).unwrap();
    assert_recorded(&before, s);
    (before, t)
}

#[track_caller]
pub(crate) fn assert_recorded(before: &GameState, after: &GameState) {
    assert_eq!(after.revision(), before.revision() + 1);
    assert_eq!(
        after.action_history().len(),
        before.action_history().len() + 1
    );
}

#[track_caller]
pub(crate) fn undo_all(s: &mut GameState, steps: impl AsRef<[(GameState, Transition)]>) {
    for (before, t) in steps.as_ref().iter().rev() {
        crate::transition::undo_delta(s, t.delta()).unwrap();
        assert_eq!(s, before);
    }
}

/// Each row runs against the same state; a rejection must not change it.
macro_rules! rejections {
    ($state:expr; $($action:expr => $error:expr),+ $(,)?) => {{
        let state: &mut $crate::GameState = $state;
        $($crate::test_support::assert_failure(state, $action, $error.into());)+
    }};
}
pub(crate) use rejections;
