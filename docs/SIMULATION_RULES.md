# Simulation rules

Project design defines gameplay. The engine can simplify a mechanic, correct a
legacy quirk or introduce a new rule. Preserve existing behavior during a
refactor. Make intentional behavior changes separately, with a short rationale
and examples in the relevant domain contract.

## Which question are we answering?

| Question | Basis for a decision |
|---|---|
| What should happen in this game? | Document the intended outcome, ordering and edge cases. Encode examples in project tests. |
| What does the implementation do today? | Inspect the handler and run focused fixtures. Investigate any disagreement with the contract. |
| What did the reference game do? | Consult the [evidence ledger](SOURCE_EVIDENCE.md). Keep uncertain claims marked UNVERIFIED. |
| Can we interpret an imported field or promise compatibility? | Validate its meaning with format evidence and fixtures. Keep unsupported inputs explicit. |

When a reference influenced a decision, retain its useful citation and briefly
describe any deliberate difference. A new design needs no legacy counterpart.
An unresolved historical question can remain in [the backlog](RULE_QUESTIONS.md)
after the project has settled its own behavior. No per-rule evidence registry
is required.

## Command pipeline

Use a functional core with an imperative shell. Keep the typed command and
[dispatch contract](ACTION_CONTRACTS.md). SimulationSession authenticates the
actor. Shared validation handles access and phase. The action entry point then
shows the checks and calculations in execution order.

| Responsibility | Implementation guidance |
|---|---|
| Facts | Read the smallest useful set of typed facts from the pre-action state. Query lazily when a missing fact could mask an earlier rejection. |
| Eligibility | Compose named predicates and fallible checks with explicit ordering. Keep player rejection distinct from missing inputs and invariant failures. |
| Resolution | Compute a domain result from facts and parameters. Make tie breaks and RNG consumption deterministic. Stage any RNG advancement. |
| Effects | Translate the result into a ProposedAction with reversible changes, events and history policy. |
| Commit | Reuse the shared preparation of history and ordinal and the atomic commit path. Publish effects only after success. |

These are responsibilities, not mandatory files or traits. Start with ordinary
Rust functions. Split a large domain into facts, eligibility, resolution and
effects modules when the split helps readers. Share checks when their semantics
and error precedence agree. Keep phase transitions explicit and use the existing
typed numerical backends for bulk map calculations.

### Regression baseline — truck allocation

Use the [truck contract](ACTION_CONTRACTS.md#trucks-and-supply-hubs) as the
baseline. Keep separate entry points for DeployTruck, ReorganizeTruck and
SetTrucks. Share settlement where their behavior agrees.

For SetTrucks, check duplicate positions across the full request, including
zero changes. Validate nonzero entries in request order against the original
state. A withdrawal cannot make a later target eligible. Check stock after
target validation, account for refund timing and apply refunds before the
single debit. Stage hub and queue changes together.

Keep those cases covered during migration. Test rejection precedence with two
simultaneous failures, including a missing later input. Compare accepted
results, events and history with the existing fixtures. A rejection must leave
state untouched. Apply followed by undo must restore all authoritative state,
including revision, RNG, fog and affected caches.

### Transaction fixtures

The [simulation test helpers](../crates/simulation/src/test_support.rs)
check the submitted actor and action, both delta revisions, the RNG change
sequence and the action ordinal. EndTurn, DeploymentEnd and final settlement
of a timed game clear history. Other successful commands append a record with
the pre-command ordinal. Each successful command advances that ordinal once.

- Use `player_step` and `player_failure` to exercise an authenticated seat
  with an explicit intent. Use `round_trip` or `checked_step` for direct
  rule fixtures that act as the current human player.
- Pass successful steps to `undo_all` in commit order. It undoes them in
  reverse and compares the complete state at each step. For a deliberately
  conflicting edit, `assert_undo_failure` checks that the conflict survives.
- Use `round_trip_patches` for isolated patch producers. It checks the applied
  state, restores the original and compares the regenerated patches in order.

Run `./scripts/dev python3 -u scripts/test_progress.py --mode simulation --heartbeat 5`
for the synthetic fixtures. The `control` mode also runs installed scenarios
with [local assets](LOCAL_GAME_ASSETS.md), including St. Vith truck placement,
deployment handoff, combat supply refresh and HQ emergency supply.

## Domain model and migration plan

The following design guides new work in `uoc-simulation`. The first round of
refactoring separated checks, calculations and patch construction in several
domains. Most handlers still build patches directly. Truck settlement uses a private overlay and HQ unit orders return a
resolved unit and a typed order update. Configurable balance parameters remain a proposal.
Migrate one command family at a time and keep existing handlers working.

### Implemented pilots and limits

- **R2.** Scenario battle rows and initial supply conditions accept 0 through
  3. The stored signed integer still accommodates invalid inputs. The shared
  [supply view](../crates/domain/src/counters.rs) recognizes
  exactly those four values. Only 3 passes the full-supply gates for dumps,
  entrenchment, defense, store and force-pool orders. Motor pool has no supply
  gate. Emergency HQ and air delivery reject 3 as ineligible. Values outside
  the range reach recovery in the original order and map to missing inputs
  (HQ retains its existing NotImplemented error, air uses MissingActionInputs).
  Zero restores one movement point with checked addition. Zero and one restore
  action points. Combat scoring and turn updates retain their separate policies.
  Survival uses the widened nonzero sum, while attacks require positive active
  steps. HQ placement, branch level and live area remain independent.
- **R3.** [HubStage](../crates/simulation/src/action_rules/logistics/resolution.rs)
  borrows the base map. The latest write per ID controls descending enumeration,
  and the ordered insert, replace and delete log supplies the undo values.
  The queue is copied on its first write. Target validation stays on the base.
  The queue change is recorded separately from hub changes (R10).
- **R4 and R9.** [Unit orders](../crates/simulation/src/action_rules/orders.rs)
  authorize an optional debit, check attachment and resolve the unit order.
  The [result](../crates/simulation/src/action_rules/orders/unit.rs) carries
  the updated unit and one typed change. Only then build patches in debit,
  unit and order-record order. Motor pool emits a unit event after any
  spending event and leaves the order tables unchanged. A late failure
  produces no debit.
- **R10.** Truck allocation and the truck card without an HQ patch one
  existing faction queue. An absent queue remains distinct from an empty one.
  Supply dumps, entrenchment and pending bridge repairs patch set membership.
  Defense orders retain the previous map entry, including absence. Each
  [patch](../crates/simulation/src/transition.rs) checks its own expected
  value in both directions. Multi-resource transitions such as turn handoff
  still use aggregate patches. Each aggregate patch stores both resource
  snapshots in one box so that smaller edits need less space in the patch
  vector. This adds one allocation per aggregate patch. If a command combines
  both granularities, derive each patch from the preceding staged result, in
  application order. A failed apply must undo the completed prefix, and a
  failed undo must replay the reverted suffix in forward order.
- **R5–R6.** [March](../crates/simulation/src/action_rules/combat/march/eligibility.rs)
  is local to the active playing faction and snapshot. Movement uses the
  playable mask, land, ownership, visible occupancy, opposing HQ positions,
  fog, movement budget, roads and cover. Control follows outgoing CSR edges
  with current river, bridge and blocked-edge data. Movement excludes hidden
  enemy origins. Authoritative retreat and bridge checks can include them.
  Missing required inputs propagate errors. A blocked step yields no choice.
  Search returns untrusted hexes. Submission checks every step again and
  consumes a private ValidatedRoute holding the actual field and unit references.
  No consumer supplies a replacement unit or state. No query cache survives
  a proposal or undo.

#### Truck staging measurement

One local debug run, 10,000 single insertions per synthetic map, with a
three-slot queue. Timing covers preparation of settlement inputs and resolution.
Allocation totals count malloc, calloc and realloc calls and requested bytes
for the filtered test process, including fixture setup. The baseline collected
all IDs in a BTreeSet and cloned the queue. Each insertion copied 4 or 1,024
base IDs respectively, versus zero for the overlay. Both copied three queue
slots. The ignored `truck_staging_benchmark` retains the timing fixture.

| Hubs | Path | Elapsed | Allocations | Requested bytes |
|---:|---|---:|---:|---:|
| 4 | Baseline | 7.79 ms | 40,605 | 3,023,097 |
| 4 | Overlay | 4.71 ms | 30,605 | 3,583,097 |
| 1,024 | Baseline | 756.06 ms | 980,700 | 105,191,276 |
| 1,024 | Overlay | 6.86 ms | 30,700 | 3,671,276 |

The small case requested 56 extra bytes per insertion. The large case is a
synthetic stress test. These figures exclude routing and commit. Measure a
representative loaded battle before expanding the overlay to another domain.

### Choose the smallest useful representation

| Decision | Representation | Example |
|---|---|---|
| Which values are meaningful? | Checked value object or enum | Supply level and command point cost |
| Which combinations are possible? | Enum with data on each variant | A bridge under repair carries its repair data |
| What can one entity decide locally? | Predicate or method on the entity | Whether a unit has surviving steps |
| What requires several entities or a map? | Pure domain calculation with explicit inputs | Combat exchange or route cost |
| What has already been checked? | Borrowed type with a restricted constructor | A route validated for this unit and snapshot |
| What should change together? | Ordered domain effects within one transaction | Spend HQ points and update a unit |

**R2 — Values and entity methods.** Begin with the full-supply check used by
HQ unit orders and emergency supply. Document the valid input range and the
existing behavior for out-of-range values at each caller. Introduce a local
checked view where the range is established. Keep the stored representation
and public interfaces stable for the pilot. Preserve the distinction between
a missing input, a player rejection and a violated invariant. A conversion
must not introduce an earlier error or silently clamp a value.

Inspect existing types before adding one. For example, [MovementPoints](../crates/numerics/src/scalar.rs)
wraps `u32`, while [UnitState](../crates/simulation/src/state.rs) stores
`move_points` as `i32`. Confirm the permitted range and any special values
before converting. Test zero, boundaries and overflow.

Keep side effects on staged entities. A local predicate can answer whether a
unit has surviving steps. The [living unit lookup](../crates/simulation/src/action_rules/mod.rs)
currently tests the sum of active and suppressed steps for nonzero. A fully
suppressed unit can pass that test and still fail an attack's active-step
check. Keep both cases in the fixtures. HQ placement, branch eligibility and
range are also distinct checks. Keep cross-entity decisions in the handler
or a domain service.

Before replacing several fields with an enum, inventory reachable combinations
in scenarios, pending arrivals, combat, undo and checkpoints. For example, an
absent position alone cannot establish elimination. Convert one invariant at
a time and review format compatibility separately.

### R3 — Private transaction overlay

Prototype copy-on-write staging for a bounded domain. Truck hubs and queues
exercise repeated writes and deletion with ID reuse. Keep the overlay inside
Simulation and scoped to a single proposal. The [authority contract](TYPE_BOUNDARIES.md)
continues to govern every read and write.

1. Borrow the immutable base. Name reads of the pre-command snapshot separately
   from reads of staged results. SetTrucks checks eligibility on the base.
   StartTurn routes supply after staged bridge repairs and straggler removal.
2. On first write, retain the original value and stage the changed object.
   Distinguish untouched, inserted, replaced and deleted entries. A deleted
   entry hides its base value. Iteration must merge keys deterministically
   and visit each live key once.
3. Apply changes in rule order. Preserve intermediate values when later
   operations depend on them. Removing the highest hub ID and adding a new
   hub may reuse that ID in the same batch. Keep enough ordered information
   to undo both operations correctly.
4. Finish by building the existing `ProposedAction`. Preserve patch order by
   default. Coalesce only after proving equivalence for apply, reverse undo,
   events and journal consumers. [Transition::rng_changes](../crates/simulation/src/transition.rs)
   exposes the ordered RNG changes. Equal final RNG bytes alone are insufficient.
5. Drop all staged data on rejection. The shared pipeline still owns revision,
   action history, ordinal and commit. Retain apply failure rollback and
   reverse-order undo. No event, cache entry or RNG advance may escape a failed
   proposal.

Measure allocations, copied data and elapsed time against the existing path on
both a small action and a representative large battle before expanding the
overlay. Record results and regressions. A full-state clone can remain in a
domain where the proposed replacement has no demonstrated benefit.

### R4 — Typed effects

Use a small domain enum when several handlers repeat the same mutation.
Keep `GameAction` for requests, domain effects for intended changes,
`StatePatch` for reversible storage updates and `DomainEvent` for notifications.
When a sequence needs an interpreter, keep it private, deterministic and fallible. Consume effects
in the order chosen by the rule. Avoid implicit triggers or a global rule
registry. A domain outcome already sufficient for one handler can stay as-is.

For example, an HQ order with a positive cost can stage a command point debit
followed by its resolved unit order. If the unit update fails, discard both.
A free order omits the debit and the spending notification. Preserve any
independent reason to emit an HQ event. Reuse the existing error classes and
keep the original validation order. Effects never accept player-supplied prices,
bypass authorization or become a new save or replay format.

### R5 — Spatial queries

Expose narrow queries for control, supply, movement and visibility. Use
the [project CSR and numerical interfaces](NUMERICAL_ARCHITECTURE.md).
Document the observer, phase, topology, terrain and dynamic dependencies of
each query. Keep unknown inputs distinct from a known unreachable cell.
A revision alone cannot distinguish two proposals or states reached after
undo. Prefer request-local results until invalidation across changes, rejection
and undo has tests. Recompute when the relevant staged inputs change.

Historical fog and intel remain authoritative. Visibility failure clears the
projection. AI planning builds its own hypotheses from `PlayerObservation`
and never receives the simulation overlay, privileged fields or raw effects.

### R6 — Validated types

Introduce typestate where several consumers rely on the same established
precondition. For a validated route, restrict construction to the checker
and bind the result to the unit, faction and exact snapshot. Consume it before
any relevant staged write or validate again. A lifetime alone cannot distinguish
two snapshots. Test stale and wrong-unit use. Keep one-off, ordered checks as
ordinary predicates to avoid a type for every possible combination.

### R11 — Combat and HQ authorization

The [combat validator](../crates/simulation/src/action_rules/combat/engagement.rs)
binds the field, visible defender, optional attacker, pre-strike strengths,
four staged draws and any payment to one proposal. Unit attacks may require
an HQ. Theater support has no unit attacker or HQ. Keep the defender check
before the draws and the attacker check after them. A successful validation
does not guarantee that loss queues, retreat or visibility refresh will
succeed. Discard the whole proposal on failure.

The [HQ unit order validator](../crates/simulation/src/action_rules/orders/authorized.rs)
binds a living placed unit, HQ, command kind, terms and optional debit to
the borrowed state. A free order still requires authorization. HQ unit orders
check branch, points and range before attachment. Combat checks attacker
attachment before HQ authorization. Preserve this distinction.

Both types have private fields and consume themselves through `propose(self)`.
That call accepts no replacement state, unit or command. The result still
passes through normal history preparation and revision-checked commit.
Neither type crosses the simulation boundary or survives as a replay record.

### R12 — Parameter constraints and input boundaries

| Owner | Constraint | Consumers |
|---|---|---|
| [Domain](../crates/domain/src/counters.rs) | Unit and HQ supply 0–3, unit XP 0–399, entrenchment 0–2 | Scenario import, session setup and applicable campaign transfers |
| Domain | HQ active plus suppressed branch levels must fit 0–3, without wrapping | Branch import, session rosters and terms, campaign returns |
| [Network kernel](../crates/kernel/src/network.rs) | Phase, source and hub values 0–100 | Scenario validation uses the same `supply_deficit` check as routing. An omitted file value defaults to 100. |
| [Scenario](../crates/scenario/src/lib.rs) | Initial hub trucks 1–5; one routing slot per size | Direct scenario validation and `SupplyConfig` |
| [Simulation](../crates/simulation/src/balance.rs) | Compiled truck capacity, new hub value and refund delays | Capacity must cover all initial sizes without exceeding the routing table. A new hub's value must be routable; it is not an input limit. |

Validate public DTOs even if the file decoder already checked them. Preserve
caller-specific errors and ordering: unknown unit precedes invalid counters,
and recovery with no eligible losses need not inspect XP. Invalid returning
forces cannot advance a campaign. Combat still clamps its scoring inputs;
that policy does not repair malformed imports. Stored field types, balance
identity bytes and action semantics are unchanged. Equal numbers such as
full supply, branch capacity and starting AP are not interchangeable.

### R7 — Balance parameters

Parameterize stable rules after their invariants are understood. Start with
one domain and pin the current defaults with deterministic fixtures.

Keep algorithms and invariants in Rust. Group tunable parameters and explicit
options by domain in an immutable ruleset as they become necessary. Scenarios
supply initial conditions, GameState owns live battle data and CampaignState
owns cross-battle progress. Include effective gameplay parameters in ruleset
identity before allowing configurable values in replay or saves. The first pilot uses immutable [truck rules](../crates/simulation/src/balance.rs)
compiled into Simulation. Both eligibility and settlement use the same capacity.

| Parameter | Default | Meaning |
|---|---:|---|
| capacity | 5 | Maximum trucks at one hub, matching the scenario input limit |
| initial_value | 100 | Value of a newly created hub, never applied to existing hubs |
| supplied_delay | 1 | Queue slot for a playing-phase return from a supplied hub |
| isolated_delay | 2 | Queue slot for a playing-phase return from an unsupplied hub |

Deployment returns always enter slot zero. Unknown supply during play still
fails before any refund is committed. No caller can override the parameters.
Changing capacity would also require reviewing scenario validation. See the
[local rules digest](PERSISTENCE_ARCHITECTURE.md#local-rules-digest) before
introducing any configurable values.
