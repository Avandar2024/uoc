//! Legacy `playbook/attack_unit.py`.
//! TODO: inspect function-specific input, output and score ordering before coding.
use crate::actions::Plan;
use crate::playbook::{Playbook, PlaybookContext};
use crate::{PlanningError, PlanningResult};
#[derive(Default)]
pub struct AttackUnit;
impl Playbook for AttackUnit {
    fn formulate(&self, _context: PlaybookContext<'_>) -> PlanningResult<Option<Plan>> {
        Err(PlanningError::NotImplemented("AttackUnit.formulate"))
    }
}
