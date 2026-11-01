//! Per-domain rule preparation. Each stub fails until rules are verified from fixtures.
//! No module in here commits patches; only rules::commit has that authority.
pub(crate) mod air_naval_support;
pub(crate) mod cards;
pub(crate) mod combat;
pub(crate) mod deployment;
pub(crate) mod headquarters;
pub(crate) mod infrastructure;
pub(crate) mod lifecycle;
pub(crate) mod logistics;
pub(crate) mod movement;
pub(crate) mod reinforcements;
