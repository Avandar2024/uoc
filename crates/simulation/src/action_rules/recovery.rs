//! Recovery consumes a prefix of *eligible* losses, not a prefix of all losses.
//! The caller supplies only inactive entries, in authoritative queue order.
use std::collections::BTreeSet;

use crate::state::RecoveryLoss as Loss;

/// Number selected from the ordered eligible list. The legacy equality check
/// follows decrement, so starting with zero exhausts the list (unit.pyc 610–636).
pub(super) fn count(budget: usize, eligible: usize) -> usize {
    if budget == 0 {
        eligible
    } else {
        budget.min(eligible)
    }
}

pub(super) fn eligible<'a>(
    losses: &'a [Loss],
    tow_blocked: &'a BTreeSet<usize>,
) -> impl Iterator<Item = Loss> + Clone + 'a {
    losses.iter().copied().filter(|loss| match loss {
        Loss::Step => true,
        Loss::Specialist(slot) => !tow_blocked.contains(slot),
    })
}
