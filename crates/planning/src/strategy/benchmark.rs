//! A/B harness CONTRACT, not fabricated head-to-head scores.
//! A paired scenario must run both seat assignments at the same seed. The
//! independent trusted simulation runner supplies outcomes and time metrics.
use crate::error::{PlanningError, PlanningResult};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BenchmarkCase {
    pub scenario_id: String,
    pub seed: u64,
    pub max_turns: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchOutcome {
    FirstWins,
    SecondWins,
    Draw,
    Incomplete,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BenchmarkReport {
    pub case: BenchmarkCase,
    pub swapped_seats: bool,
    pub result: MatchOutcome,
    pub elapsed_millis: u64,
    pub planning_nodes: u64,
    pub invalid_actions: u32,
}
pub trait BenchmarkRunner {
    fn run(&mut self, case: &BenchmarkCase, swapped_seats: bool)
    -> PlanningResult<BenchmarkReport>;
    fn run_pair(&mut self, case: &BenchmarkCase) -> PlanningResult<[BenchmarkReport; 2]> {
        Ok([self.run(case, false)?, self.run(case, true)?])
    }
}
pub struct MissingBenchmarkRunner;
impl BenchmarkRunner for MissingBenchmarkRunner {
    fn run(&mut self, _: &BenchmarkCase, _: bool) -> PlanningResult<BenchmarkReport> {
        Err(PlanningError::NotImplemented(
            "AI scenario benchmark runner",
        ))
    }
}
