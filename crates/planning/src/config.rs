//! ai.yml provides an ordered sequence of mission entries, not an unordered priority table.
//! Legacy `_set_missions()` filters entries by campaign `play_level`; it also picks per-level
//! board parameters with a `default` fallback. The actual YAML schema still requires fixtures.
use crate::catalog::MissionKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunPolicy {
    /// Legacy `Mission._RUN_IT_ONCE = False`: eligible to propose again on later ticks.
    Repeated,
    /// A mission is run once until invalidated. Exact per-class values need source verification.
    OnceUntilInvalidated,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionRegistration {
    pub kind: MissionKind,
    /// If empty, accepted at every AI play level (matches source filtering behavior).
    pub play_levels: Vec<u32>,
    pub run_policy: RunPolicy,
    /// Typed mission-specific settings are not guessed from missing ai.yml.
    /// Future port should replace this with per-kind config variants.
    pub requires_config_validation: bool,
}
impl MissionRegistration {
    /// A metadata-only registration. Mission-specific YAML options MUST still be validated.
    pub fn legacy_default(kind: MissionKind) -> Option<Self> {
        let descriptor = kind.descriptor()?;
        Some(Self {
            kind,
            play_levels: Vec::new(),
            run_policy: if descriptor.legacy_run_once {
                RunPolicy::OnceUntilInvalidated
            } else {
                RunPolicy::Repeated
            },
            requires_config_validation: true,
        })
    }
    pub fn applies_to(&self, level: u32) -> bool {
        self.play_levels.is_empty() || self.play_levels.contains(&level)
    }
}
#[derive(Clone, Debug, Default)]
pub struct MissionConfig {
    /// List ordering is intentionally preserved, matching AI._set_missions and AI.tick.
    pub missions: Vec<MissionRegistration>,
    /// Do not silently default level values: original game derives this from campaign.
    pub play_level: Option<u32>,
}
impl MissionConfig {
    pub fn active_entries(&self) -> impl Iterator<Item = &MissionRegistration> {
        self.missions
            .iter()
            .filter(move |m| self.play_level.is_some_and(|l| m.applies_to(l)))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn level_filter_preserves_original_order() {
        let a = MissionRegistration {
            kind: MissionKind::ObjectivesStatic,
            play_levels: vec![1],
            run_policy: RunPolicy::Repeated,
            requires_config_validation: false,
        };
        let b = MissionRegistration {
            kind: MissionKind::RepairBridge,
            play_levels: vec![],
            run_policy: RunPolicy::Repeated,
            requires_config_validation: false,
        };
        let c = MissionRegistration {
            kind: MissionKind::DeployHQ,
            play_levels: vec![2],
            run_policy: RunPolicy::Repeated,
            requires_config_validation: false,
        };
        let cfg = MissionConfig {
            missions: vec![a, b, c],
            play_level: Some(1),
        };
        assert_eq!(
            cfg.active_entries().map(|e| e.kind).collect::<Vec<_>>(),
            vec![MissionKind::ObjectivesStatic, MissionKind::RepairBridge]
        );
    }
}
