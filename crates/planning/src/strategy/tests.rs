//! These fixtures test the strategy CONTROL PLANE only.
//! Constant fixture scores are NOT military evaluation models.
use super::candidate::{
    CandidateContext, CandidatePlan, ClaimResolver, ResourceClaims, ResourceKey, validate_bundle,
};
use super::decision::CompetitiveDecision;
use super::difficulty::{Difficulty, StrategyLimits};
use super::score::{EvaluationContext, PlanEvaluator, ScoreBreakdown};
use super::search::{BoundedSubsetSearch, PlanSearch};
use crate::actions::{MissingGuardEvaluator, Plan, PlannedStep, SearchBudget};
use crate::board::ObservedBoard;
use crate::catalog::MissionKind;
use crate::config::RunPolicy;
use crate::coordinator::{ActionCommitFeedback, ActionCommitStatus, AiCoordinator, AiPulse};
use crate::error::{EvaluationResult, PlanningError, PlanningResult};
use crate::missions::{Mission, MissionContext, MissionPipeline, MissionSearchOutcome};
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::{FactionId, GameAction, HqId, UnitId};
use uoc_observation::{PlayerObservation, VisibleParts};

fn obs() -> PlayerObservation {
    PlayerObservation::from_filtered_parts(FactionId(1), 7, VisibleParts::default())
}
fn plan(kind: MissionKind) -> Plan {
    Plan {
        origin: kind,
        steps: vec![PlannedStep::new(GameAction::EndTurn).with_reviewed_guards("fixture-only")],
        reserve_before_first: BTreeSet::new(),
        description: "fixture (not tactics)",
    }
}
fn candidate(kind: MissionKind, unit: u32) -> CandidatePlan {
    let mut claims = ResourceClaims::default();
    claims.exclusive_units.insert(UnitId(unit));
    CandidatePlan::reviewed(plan(kind), claims, BTreeSet::new(), "synthetic fixture").unwrap()
}
struct SumCount;
impl PlanEvaluator for SumCount {
    fn evaluate(
        &self,
        _: EvaluationContext<'_>,
        bundle: &[&CandidatePlan],
    ) -> EvaluationResult<Option<ScoreBreakdown>> {
        Ok(Some(ScoreBreakdown::checked_sum(vec![(
            "fixture_count",
            bundle.len() as i64,
        )])?))
    }
}
struct MissingInfo;
impl PlanEvaluator for MissingInfo {
    fn evaluate(
        &self,
        _: EvaluationContext<'_>,
        _: &[&CandidatePlan],
    ) -> EvaluationResult<Option<ScoreBreakdown>> {
        Ok(None)
    }
}
fn context<'a>(
    observation: &'a PlayerObservation,
    board: &'a ObservedBoard,
) -> EvaluationContext<'a> {
    EvaluationContext {
        observed: observation,
        board,
        horizon_turns: 1,
    }
}
#[test]
fn different_missions_combine_when_resource_disjoint() {
    let observation = obs();
    let board = ObservedBoard::from_observation(&observation);
    let candidates = vec![
        candidate(MissionKind::ObjectivesStatic, 1),
        candidate(MissionKind::RepairBridge, 2),
    ];
    let result = BoundedSubsetSearch
        .search(
            context(&observation, &board),
            &candidates,
            &BTreeMap::new(),
            &SumCount,
            Difficulty::Hard.limits(),
        )
        .unwrap();
    assert_eq!(result.selected_indices, vec![0, 1]);
    assert_eq!(result.score.unwrap().value.0, 2);
    assert_eq!(result.trace.unscored_bundles, 0);
}
#[test]
fn same_unit_is_exclusive_and_cannot_be_planned_twice() {
    let observation = obs();
    let board = ObservedBoard::from_observation(&observation);
    let candidates = vec![
        candidate(MissionKind::ObjectivesStatic, 1),
        candidate(MissionKind::RepairBridge, 1),
    ];
    assert!(validate_bundle(&candidates, &[0, 1], &BTreeMap::new()).is_err());
    let result = BoundedSubsetSearch
        .search(
            context(&observation, &board),
            &candidates,
            &BTreeMap::new(),
            &SumCount,
            Difficulty::Hard.limits(),
        )
        .unwrap();
    assert_eq!(result.selected_indices, vec![0]); // deterministic equal-score tie-break
}
#[test]
fn prerequisite_must_be_scheduled_before_its_consumer() {
    let root = candidate(MissionKind::RepairBridge, 1);
    let mut deps = BTreeSet::new();
    deps.insert(MissionKind::RepairBridge);
    let child = CandidatePlan::reviewed(
        plan(MissionKind::ObjectivesStatic),
        ResourceClaims::default(),
        deps,
        "fixture",
    )
    .unwrap();
    let candidates = vec![child, root];
    assert!(validate_bundle(&candidates, &[0, 1], &BTreeMap::new()).is_err());
    assert!(validate_bundle(&candidates, &[1, 0], &BTreeMap::new()).is_ok());
}
#[test]
fn unknown_stock_is_an_error_not_a_free_supply_pool() {
    let mut claim = ResourceClaims::default();
    claim.quantitative.insert(ResourceKey::Trucks(HqId(4)), 1);
    let candidates = vec![
        CandidatePlan::reviewed(
            plan(MissionKind::RepairBridge),
            claim,
            BTreeSet::new(),
            "fixture",
        )
        .unwrap(),
    ];
    assert_eq!(
        validate_bundle(&candidates, &[0], &BTreeMap::new()),
        Err(PlanningError::MissingObservation)
    );
    let observation = obs();
    let board = ObservedBoard::from_observation(&observation);
    assert_eq!(
        BoundedSubsetSearch
            .search(
                context(&observation, &board),
                &candidates,
                &BTreeMap::new(),
                &SumCount,
                Difficulty::Normal.limits()
            )
            .unwrap_err(),
        PlanningError::MissingObservation
    );
}
#[test]
fn unknown_score_does_not_silently_pick_a_plan() {
    let observation = obs();
    let board = ObservedBoard::from_observation(&observation);
    let candidates = vec![candidate(MissionKind::ObjectivesStatic, 1)];
    assert_eq!(
        BoundedSubsetSearch
            .search(
                context(&observation, &board),
                &candidates,
                &BTreeMap::new(),
                &MissingInfo,
                Difficulty::Normal.limits()
            )
            .unwrap_err(),
        PlanningError::MissingObservation
    );
}
#[test]
fn bounded_search_reports_node_budget_and_terminates() {
    let observation = obs();
    let board = ObservedBoard::from_observation(&observation);
    let candidates = vec![
        candidate(MissionKind::ObjectivesStatic, 1),
        candidate(MissionKind::RepairBridge, 2),
        candidate(MissionKind::DeployHQ, 3),
    ];
    let caps = StrategyLimits {
        max_nodes: 1,
        max_candidates: 3,
        max_bundle_size: 3,
        max_steps_per_plan: 10,
        horizon_turns: 1,
    };
    let result = BoundedSubsetSearch
        .search(
            context(&observation, &board),
            &candidates,
            &BTreeMap::new(),
            &SumCount,
            caps,
        )
        .unwrap();
    assert_eq!(result.trace.visited_nodes, 1);
    assert!(result.trace.truncated);
}
struct FixtureMission {
    kind: MissionKind,
}
impl Mission for FixtureMission {
    fn kind(&self) -> MissionKind {
        self.kind
    }
    fn find_future_state(&mut self, _: MissionContext<'_>) -> PlanningResult<MissionSearchOutcome> {
        Ok(MissionSearchOutcome::Proposed(plan(self.kind)))
    }
}
struct FixtureClaims;
impl ClaimResolver for FixtureClaims {
    fn resolve(&self, _: CandidateContext<'_>, plan: Plan) -> PlanningResult<CandidatePlan> {
        let mut claims = ResourceClaims::default();
        if plan.origin == MissionKind::ObjectivesStatic {
            claims.exclusive_units.insert(UnitId(1));
        }
        if plan.origin == MissionKind::RepairBridge {
            claims.exclusive_units.insert(UnitId(2));
        }
        CandidatePlan::reviewed(plan, claims, BTreeSet::new(), "synthetic test source")
    }
}
#[test]
fn competitive_decision_dispatches_via_existing_coordinator_and_waits_for_feedback() {
    let mut pipeline = MissionPipeline::new();
    pipeline.push(
        Box::new(FixtureMission {
            kind: MissionKind::ObjectivesStatic,
        }),
        RunPolicy::Repeated,
    );
    pipeline.push(
        Box::new(FixtureMission {
            kind: MissionKind::RepairBridge,
        }),
        RunPolicy::Repeated,
    );
    let decision = CompetitiveDecision::new(
        Difficulty::Hard,
        Box::new(FixtureClaims),
        Box::new(SumCount),
        Box::new(BoundedSubsetSearch),
    );
    let mut agent = AiCoordinator::with_decision(pipeline, Box::new(decision));
    let observation = obs();
    let board = ObservedBoard::from_observation(&observation);
    let budget = SearchBudget::new(128, 16).unwrap();
    let action = match agent
        .tick(&observation, &board, &MissingGuardEvaluator, budget)
        .unwrap()
    {
        AiPulse::Proposal(a) => a,
        other => panic!("unexpected {other:?}"),
    };
    assert_eq!(action.mission, MissionKind::ObjectivesStatic);
    assert!(matches!(
        agent
            .tick(&observation, &board, &MissingGuardEvaluator, budget)
            .unwrap(),
        AiPulse::AwaitingCommit { .. }
    ));
    agent
        .on_feedback(ActionCommitFeedback {
            id: action.id,
            status: ActionCommitStatus::Rejected {
                reason: crate::coordinator::RejectionClass::InvalidAction,
            },
        })
        .unwrap();
    assert!(matches!(
        agent
            .tick(&observation, &board, &MissingGuardEvaluator, budget)
            .unwrap(),
        AiPulse::Interrupted { .. }
    ));
}

#[test]
fn proposing_alternatives_does_not_consume_run_once_missions() {
    let mut pipeline = MissionPipeline::new();
    pipeline.push(
        Box::new(FixtureMission {
            kind: MissionKind::ObjectivesStatic,
        }),
        RunPolicy::OnceUntilInvalidated,
    );
    pipeline.push(
        Box::new(FixtureMission {
            kind: MissionKind::RepairBridge,
        }),
        RunPolicy::Repeated,
    );
    let observation = obs();
    let board = ObservedBoard::from_observation(&observation);
    let ctx = MissionContext {
        observed: &observation,
        board: &board,
        budget: SearchBudget::new(10, 10).unwrap(),
    };
    assert_eq!(pipeline.propose_candidates(ctx, 10).unwrap().len(), 2);
    // Only the chosen mission gets marked; the unchosen once-only candidate persists.
    pipeline.mark_selected(MissionKind::RepairBridge);
    assert_eq!(pipeline.propose_candidates(ctx, 10).unwrap().len(), 2);
    pipeline.mark_selected(MissionKind::ObjectivesStatic);
    assert_eq!(pipeline.propose_candidates(ctx, 10).unwrap().len(), 1);
}
struct ForgedScorelessSearch;
impl PlanSearch for ForgedScorelessSearch {
    fn search(
        &mut self,
        _: EvaluationContext<'_>,
        _: &[CandidatePlan],
        _: &BTreeMap<ResourceKey, u32>,
        _: &dyn PlanEvaluator,
        _: StrategyLimits,
    ) -> PlanningResult<super::search::SearchResult> {
        Ok(super::search::SearchResult {
            selected_indices: vec![0],
            score: None,
            trace: Default::default(),
        })
    }
}
#[test]
fn injected_search_cannot_dispatch_an_unscored_plan() {
    let mut pipeline = MissionPipeline::new();
    pipeline.push(
        Box::new(FixtureMission {
            kind: MissionKind::ObjectivesStatic,
        }),
        RunPolicy::Repeated,
    );
    let decision = CompetitiveDecision::new(
        Difficulty::Normal,
        Box::new(FixtureClaims),
        Box::new(SumCount),
        Box::new(ForgedScorelessSearch),
    );
    let mut agent = AiCoordinator::with_decision(pipeline, Box::new(decision));
    let observation = obs();
    let board = ObservedBoard::from_observation(&observation);
    assert_eq!(
        agent
            .tick(
                &observation,
                &board,
                &MissingGuardEvaluator,
                SearchBudget::new(20, 10).unwrap()
            )
            .unwrap_err(),
        PlanningError::InvalidCandidate {
            reason: "unscored search result cannot execute"
        }
    );
    assert!(!agent.has_pending_action());
}
