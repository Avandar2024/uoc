//! Legacy `playbook/clear_route.py`.
//! TODO: inspect function-specific input, output and score ordering before coding.
use crate::{PlanningError,PlanningResult};
use crate::playbook::{Playbook,PlaybookContext};
use crate::actions::Plan;
#[derive(Default)]
pub struct ClearRoute;
impl Playbook for ClearRoute {
    fn formulate(&self, _context:PlaybookContext<'_>) -> PlanningResult<Option<Plan>> {
        Err(PlanningError::NotImplemented("ClearRoute.formulate"))
    }
}
