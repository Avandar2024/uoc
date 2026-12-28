//! Imported HQ action eligibility. Source paths are relative to uoc2/state.
use super::{CommandTerm, HqId, ScenarioResult, invalid};
use serde::Deserialize;
use std::collections::BTreeMap;

// entities/data_validation/decompiled_hq.py:11-18.
#[derive(Deserialize)]
#[serde(default)]
pub(super) struct Level {
    level: u8,
    suppressed: u8,
}

impl Default for Level {
    fn default() -> Self {
        Self {
            level: 1,
            suppressed: 0,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Term {
    action: String,
    level: u8,
    cost: u16,
}

// decompiled_constants.py:24. Only a declared branch can inherit the
// schema default. An absent branch_levels document still needs a template.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HqBranch {
    ForcePool,
    Intel,
    Operations,
    Logistics,
    Engineering,
}

fn branch_id(name: &str) -> ScenarioResult<HqBranch> {
    match name {
        "force_pool" => Ok(HqBranch::ForcePool),
        "intel" => Ok(HqBranch::Intel),
        "operations" => Ok(HqBranch::Operations),
        "logistics" => Ok(HqBranch::Logistics),
        "engineering" => Ok(HqBranch::Engineering),
        _ => Err(invalid("unknown HQ branch")),
    }
}

/// Preserve every branch, including those with no registered commands.
/// The schema supplies a default entry for each omitted branch (hq.py:17).
pub(super) fn roster(
    levels: &BTreeMap<String, Level>,
) -> ScenarioResult<BTreeMap<HqBranch, (u8, u8)>> {
    use HqBranch::*;
    let defaults = Level::default();
    let mut result = BTreeMap::from([
        (ForcePool, (defaults.level, defaults.suppressed)),
        (Intel, (defaults.level, defaults.suppressed)),
        (Operations, (defaults.level, defaults.suppressed)),
        (Logistics, (defaults.level, defaults.suppressed)),
        (Engineering, (defaults.level, defaults.suppressed)),
    ]);
    for (name, level) in levels {
        result.insert(branch_id(name)?, (level.level, level.suppressed));
    }
    Ok(result)
}

pub(super) fn command_terms(
    hq: HqId,
    mut levels: BTreeMap<String, Level>,
    branches: BTreeMap<String, Vec<Term>>,
) -> ScenarioResult<Vec<CommandTerm>> {
    for (name, branch) in &levels {
        branch_id(name)?;
        if uoc_domain::full_branch_level(branch.level, branch.suppressed).is_none() {
            return Err(invalid("HQ branch level and suppression exceed three"));
        }
    }
    let mut terms = Vec::new();
    for (name, actions) in branches {
        let id = branch_id(&name)?;
        // branch_suppress already decrements level (entities/decompiled_hq.py:368-387).
        // HQMethodsMixin.branch_level reads it directly (entities_view/decompiled_hq.py:10-15).
        let branch = levels.remove(&name).unwrap_or_default();
        terms.extend(actions.into_iter().map(|term| CommandTerm {
            hq,
            branch: id,
            action: term.action,
            level: branch.level,
            suppressed: branch.suppressed,
            required: term.level,
            cost: term.cost,
        }));
    }
    Ok(terms)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn import(yaml: &str) -> ScenarioResult<Vec<CommandTerm>> {
        command_terms(
            HqId(7),
            serde_yaml_ng::from_str(yaml)?,
            serde_yaml_ng::from_str("logistics: [{action: supply_emergency, level: 2, cost: 1}]")?,
        )
    }

    #[test]
    fn suppression_is_not_subtracted_twice() {
        let terms = import("logistics: {level: 2, suppressed: 1}").unwrap();
        let term = &terms[0];
        assert_eq!(
            (term.hq, term.level, term.required, term.cost),
            (HqId(7), 2, 2, 1)
        );
        assert_eq!(term.action, "supply_emergency");
        assert_eq!(term.suppressed, 1);
        assert_eq!(term.branch, HqBranch::Logistics);
        assert_eq!(
            import("logistics: {level: 0, suppressed: 3}").unwrap()[0].level,
            0
        );
    }

    #[test]
    #[ignore = "requires installed France campaign HQ data"]
    fn antwerp_engineering_retains_level_two() {
        let root = std::path::PathBuf::from(std::env::var_os("UOC_SOURCE_ROOT").unwrap());
        let path = root
            .join("_packages/base/data/campaigns/france.usc/scenarios/advance_on_antwerp/hqs.yml");
        let rows: Vec<super::super::Headquarters> = super::super::read(path).unwrap();
        let row = rows.into_iter().find(|h| h.id == 4).unwrap();
        assert_eq!(row.branch_levels["engineering"].suppressed, 1);
        let terms = command_terms(HqId(row.id), row.branch_levels, row.branches).unwrap();
        let crossing = terms.iter().find(|t| t.action == "river_crossing").unwrap();
        assert_eq!(crossing.suppressed, 1);
        assert_eq!(
            (crossing.level, crossing.required, crossing.cost),
            (2, 2, 2)
        );
    }

    #[test]
    fn roster_keeps_available_and_suppressed_branches_without_commands() {
        let levels =
            serde_yaml_ng::from_str("intel: {level: 0, suppressed: 2}\nengineering: {level: 3}")
                .unwrap();
        let rows = roster(&levels).unwrap();
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[&HqBranch::Intel], (0, 2));
        assert_eq!(rows[&HqBranch::Engineering], (3, 0));
        assert_eq!(rows[&HqBranch::Logistics], (1, 0));
    }

    #[test]
    fn branch_defaults_preserve_explicit_zero() {
        for yaml in ["{}", "logistics: {}", "logistics: {suppressed: 2}"] {
            assert_eq!(import(yaml).unwrap()[0].level, 1);
        }
        assert_eq!(import("logistics: {level: 0}").unwrap()[0].level, 0);
    }

    #[test]
    fn invalid_levels_reject_the_entire_roster_even_for_unused_branches() {
        for yaml in [
            "logistics: {level: 3, suppressed: 1}",
            "intel: {level: 255, suppressed: 255}",
            "engineering: {level: -1}",
            "unknown: {}",
        ] {
            assert!(import(yaml).is_err(), "{yaml}");
        }
        assert!(
            command_terms(
                HqId(7),
                BTreeMap::new(),
                [("unknown".into(), vec![])].into()
            )
            .is_err()
        );
    }
}
