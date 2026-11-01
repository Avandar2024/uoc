#!/usr/bin/env python3
"""Structural strategy contract checks, not a substitute for cargo check/test."""
import re,sys,tomllib
from pathlib import Path
r=Path(__file__).resolve().parents[1]; s=r/'crates/planning/src'; errors=[]
required={
 'strategy/mod.rs':['candidate','difficulty','score','search','decision','benchmark'],
 'strategy/candidate.rs':['pub trait CandidateGenerator','pub trait ClaimResolver','pub trait ResourceStockProvider','validate_bundle(','MissionCandidateGenerator','MissingClaimResolver'],
 'strategy/difficulty.rs':['pub enum Difficulty','Normal','Hard','Expert','max_nodes','max_bundle_size'],
 'strategy/score.rs':['pub trait PlanEvaluator','pub struct PlanScore','MissingPlanEvaluator','checked_sum('],
 'strategy/search.rs':['pub trait PlanSearch','pub struct BoundedSubsetSearch','visited_nodes','truncated','MissingPlanSearch'],
 'strategy/decision.rs':['pub trait DecisionPolicy','LegacyFirstFit','CompetitiveDecision','mark_selected(','validate_bundle(','search exceeded node budget'],
 'strategy/prediction.rs':['pub trait ForwardModel','pub trait BeliefSampler','MissingForwardModel','MissingBeliefSampler'],
 'strategy/benchmark.rs':['pub trait BenchmarkRunner','run_pair(','swapped_seats','MissingBenchmarkRunner'],
 'strategy/tests.rs':['same_unit_is_exclusive','unknown_stock_is_an_error','unknown_score_does_not','bounded_search_reports','competitive_decision_dispatches'],
 'missions.rs':['pub fn propose_candidates','pub fn mark_selected'],
 'coordinator.rs':['pub fn with_decision','self.decision.select('],
}
for path,tokens in required.items():
 f=s/path
 if not f.is_file():errors.append('missing '+str(f));continue
 content=f.read_text()
 for token in tokens:
  if token not in content:errors.append(f'{path}: missing {token}')
 if path.startswith('strategy/') and re.search(r'(?m)^\s*use\s+(?:uoc_simulation|bevy|uoc_runtime)\b',content):
  errors.append(f'{path}: authority dependency forbidden')
with (r/'crates/planning/Cargo.toml').open('rb') as f:deps=tomllib.load(f)['dependencies']
if {'uoc-simulation','bevy','uoc-runtime','petgraph'} & deps.keys():errors.append('unsafe planning dependency')
t=(r/'scripts/test_progress.py').read_text()
if '--mode' not in t or '"strategy"' not in t:errors.append('missing dedicated strategy test mode')
if errors:
 print('STRATEGY CONTRACT FAIL\n'+'\n'.join(errors));sys.exit(1)
print('Strategy interfaces, authority boundary, source baseline, and tests: static PASS')
