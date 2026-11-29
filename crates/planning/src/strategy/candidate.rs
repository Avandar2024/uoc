//! Evidence-bearing candidates and conservative shared-resource conflict checks.
//! ResourceClaims is a DECLARATION by a trusted generator, not inferred from an
//! action name. Until action effects are implemented, the default resolver fails.
use crate::actions::{Plan, SearchBudget};
use crate::board::BoardQuery;
use crate::catalog::MissionKind;
use crate::error::{PlanningError, PlanningResult};
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::{HexId, HqId, UnitId};
use uoc_observation::PlayerObservation;

#[derive(Clone, Copy)]
pub struct CandidateContext<'a> {
    pub observed: &'a PlayerObservation,
    pub board: &'a dyn BoardQuery,
    pub budget: SearchBudget,
}
/// One generator may expose several alternative plans. No candidate means normal
/// exhaustion; a missing implementation MUST return `Err(NotImplemented)`.
pub trait CandidateGenerator: Send {
    fn generate(&mut self, context: CandidateContext<'_>) -> PlanningResult<Vec<Plan>>;
}
/// A resource pool that a plan can consume. Values are integer reservations,
/// NOT gameplay movement or logistics costs until the rules have been recovered.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResourceKey {
    Trucks(HqId),
    Supplies(HqId),
    SharedActionPool(&'static str),
}

#[derive(Clone, Debug, Default)]
pub struct ResourceClaims {
    pub exclusive_units: BTreeSet<UnitId>,
    pub exclusive_hqs: BTreeSet<HqId>,
    /// Objective occupation, exclusive bridge crossing etc. Only claim if required.
    pub exclusive_hexes: BTreeSet<HexId>,
    /// Positive quantity is explicitly reserved. Allocation limits are externally
    /// provided from observations; no hidden logistics inventory may be used.
    pub quantitative: BTreeMap<ResourceKey, u32>,
}
impl ResourceClaims {
    fn conflicts_with(&self, other: &Self) -> bool {
        !self.exclusive_units.is_disjoint(&other.exclusive_units)
            || !self.exclusive_hqs.is_disjoint(&other.exclusive_hqs)
            || !self.exclusive_hexes.is_disjoint(&other.exclusive_hexes)
    }
}
/// Per-candidate attestation is explicit. Public fields cannot accidentally
/// turn an unchecked Plan into a verified CandidatePlan.
#[derive(Clone, Debug)]
pub struct CandidatePlan {
    plan: Plan,
    claims: ResourceClaims,
    prerequisites: BTreeSet<MissionKind>,
    evidence: &'static str,
}
impl CandidatePlan {
    /// The caller must actually audit claimed units/resources and guard callbacks.
    /// A nonempty marker is traceability, NOT a cryptographic proof of correctness.
    pub fn reviewed(
        plan: Plan,
        claims: ResourceClaims,
        prerequisites: BTreeSet<MissionKind>,
        evidence: &'static str,
    ) -> PlanningResult<Self> {
        plan.validate_shape()?;
        if evidence.trim().is_empty() {
            return Err(PlanningError::InvalidCandidate {
                reason: "missing claim provenance",
            });
        }
        if prerequisites.contains(&plan.origin) {
            return Err(PlanningError::InvalidCandidate {
                reason: "self-dependent mission",
            });
        }
        Ok(Self {
            plan,
            claims,
            prerequisites,
            evidence,
        })
    }
    pub fn plan(&self) -> &Plan {
        &self.plan
    }
    pub fn claims(&self) -> &ResourceClaims {
        &self.claims
    }
    pub fn prerequisites(&self) -> &BTreeSet<MissionKind> {
        &self.prerequisites
    }
    pub fn evidence(&self) -> &'static str {
        self.evidence
    }
}
/// Returns the reviewed resource footprint of a specific candidate.
/// IMPORTANT: never use empty claims as a default; the implementation must
/// inspect the action sequence and its effects before making this assertion.
pub trait ClaimResolver: Send + Sync {
    fn resolve(&self, context: CandidateContext<'_>, plan: Plan) -> PlanningResult<CandidatePlan>;
}
pub struct MissingClaimResolver;
impl ClaimResolver for MissingClaimResolver {
    fn resolve(&self, _: CandidateContext<'_>, _: Plan) -> PlanningResult<CandidatePlan> {
        Err(PlanningError::NotImplemented(
            "cross-mission resource-claim analysis",
        ))
    }
}
/// Validates a sequence of indices in the original candidate list. A caller may
/// select only one candidate per MissionKind. A dependency must appear EARLIER
/// in the bundle. Quantitative claims never infer an unobserved stock level.
pub fn validate_bundle(
    candidates: &[CandidatePlan],
    indices: &[usize],
    stock: &BTreeMap<ResourceKey, u32>,
) -> PlanningResult<()> {
    if indices.is_empty() {
        return Err(PlanningError::InvalidCandidate {
            reason: "empty mission bundle",
        });
    }
    let mut kinds = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut units = BTreeSet::new();
    let mut hqs = BTreeSet::new();
    let mut hexes = BTreeSet::new();
    let mut totals: BTreeMap<ResourceKey, u32> = BTreeMap::new();
    for &index in indices {
        if !seen.insert(index) {
            return Err(PlanningError::InvalidCandidate {
                reason: "duplicate candidate index",
            });
        }
        let Some(candidate) = candidates.get(index) else {
            return Err(PlanningError::InvalidCandidate {
                reason: "candidate index out of range",
            });
        };
        if !candidate.prerequisites().is_subset(&kinds) {
            return Err(PlanningError::InvalidCandidate {
                reason: "mission dependency not scheduled before consumer",
            });
        }
        if !kinds.insert(candidate.plan().origin) {
            return Err(PlanningError::InvalidCandidate {
                reason: "duplicate mission kind in bundle",
            });
        }
        let c = candidate.claims();
        if !units.is_disjoint(&c.exclusive_units)
            || !hqs.is_disjoint(&c.exclusive_hqs)
            || !hexes.is_disjoint(&c.exclusive_hexes)
        {
            return Err(PlanningError::InvalidCandidate {
                reason: "exclusive resource conflict",
            });
        }
        units.extend(c.exclusive_units.iter().copied());
        hqs.extend(c.exclusive_hqs.iter().copied());
        hexes.extend(c.exclusive_hexes.iter().copied());
        for (key, value) in &c.quantitative {
            let Some(available) = stock.get(key) else {
                return Err(PlanningError::MissingObservation);
            };
            let sum = totals
                .get(key)
                .copied()
                .unwrap_or(0)
                .checked_add(*value)
                .ok_or(PlanningError::InvalidCandidate {
                    reason: "resource reservation overflow",
                })?;
            if sum > *available {
                return Err(PlanningError::InvalidCandidate {
                    reason: "resource stock exceeded",
                });
            }
            totals.insert(key.clone(), sum);
        }
    }
    Ok(())
}
/// A conservative quick-prune; complete validation happens before evaluation.
pub(crate) fn conflicts(a: &CandidatePlan, b: &CandidatePlan) -> bool {
    a.plan.origin == b.plan.origin || a.claims.conflicts_with(&b.claims)
}

/// Adapter keeping the legacy Mission trait as one of many candidate generators.
/// Generated alternatives are not marked executed until the decision is selected.
pub struct MissionCandidateGenerator<'a> {
    pub pipeline: &'a mut crate::missions::MissionPipeline,
}
impl CandidateGenerator for MissionCandidateGenerator<'_> {
    fn generate(&mut self, context: CandidateContext<'_>) -> PlanningResult<Vec<Plan>> {
        self.pipeline.propose_candidates(
            crate::missions::MissionContext {
                observed: context.observed,
                board: context.board,
                budget: context.budget,
            },
            context.budget.max_candidates,
        )
    }
}

/// Returns per-observation visible resource inventory. The provider must not
/// cache inventories across revisions without checking both viewer and revision.
/// An unimplemented provider returns an empty *known record*; any positive
/// quantitative claim then fails with MissingObservation, never infinite stock.
pub trait ResourceStockProvider: Send + Sync {
    fn visible_stock(
        &self,
        context: CandidateContext<'_>,
    ) -> PlanningResult<BTreeMap<ResourceKey, u32>>;
}
pub struct NoKnownStock;
impl ResourceStockProvider for NoKnownStock {
    fn visible_stock(&self, _: CandidateContext<'_>) -> PlanningResult<BTreeMap<ResourceKey, u32>> {
        Ok(BTreeMap::new())
    }
}
