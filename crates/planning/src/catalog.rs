//! Exact mission keys from `missions/__init__.py::mission_key_2_cls`.
//! A file/class existing on disk does not prove it is registered in this map.
//! List order in ai.yml, not enum declaration order, decides priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MissionKind {
    ObjectivesStatic,
    ObjectivesDefendPlaceUnit,
    ObjectivesDefendFrontLine,
    ObjectivesDefendStrategic,
    MoveUnitsToBetterPosition,
    ClearRailCut,
    OpportunisticAttack,
    OpportunisticMoveAndAttack,
    AttackTargets,
    KillTargets,
    TheaterAssetAttacks,
    EntrenchUnit,
    SetDefenseMarkers,
    AddSecurityUnit,
    EmergencySupplyUnit,
    DeployHQ,
    MoveHQ,
    ReorgTruck,
    DeployTruck,
    CutEnemySupply,
    RepairBridge,
    DestroyBridge,
    FixEntrenchedUnits,
}
#[derive(Clone, Copy, Debug)]
pub struct MissionDescriptor {
    pub kind: MissionKind,
    pub key: &'static str,
    pub python_class: &'static str,
    pub source: &'static str,
    pub line: usize,
    pub file_has_failure_marker: bool,
    /// Explicit class-level _RUN_IT_ONCE (or inherited False).
    pub legacy_run_once: bool,
    /// Exact `_INIT_RUN_DATA_ON` strings from the class, not guessed dependencies.
    pub legacy_reinit_on: &'static [&'static str],
    /// Legacy class docstring; descriptive only, not a precise behavioral contract.
    pub legacy_description: &'static str,
}
pub const REGISTERED_MISSIONS: &[MissionDescriptor] = &[
    MissionDescriptor {kind:MissionKind::ObjectivesStatic,key:"objectives_static",python_class:"ObjectivesDefendStatic",source:"state/ai/missions/decompiled_objectives_defend.py",line:11,file_has_failure_marker:false,legacy_run_once:true,legacy_reinit_on:&[],legacy_description:"Leave units on not static positions" },
    MissionDescriptor {kind:MissionKind::ObjectivesDefendPlaceUnit,key:"objectives_defend_place_unit",python_class:"ObjectivesDefendPlaceUnit",source:"state/ai/missions/decompiled_objectives_defend.py",line:24,file_has_failure_marker:false,legacy_run_once:true,legacy_reinit_on:&["ownership","fow","kill_enemy"],legacy_description:"Place units on not occupied objectives" },
    MissionDescriptor {kind:MissionKind::ObjectivesDefendFrontLine,key:"objectives_defend_front_line",python_class:"ObjectivesDefendFrontLine",source:"state/ai/missions/decompiled_objectives_defend.py",line:148,file_has_failure_marker:false,legacy_run_once:true,legacy_reinit_on:&[],legacy_description:"Position units on the front line to prevent enemy movement toward objectives in the next turn." },
    MissionDescriptor {kind:MissionKind::ObjectivesDefendStrategic,key:"objectives_defend_strategic",python_class:"ObjectivesDefendStrategic",source:"state/ai/missions/decompiled_objectives_defend.py",line:189,file_has_failure_marker:false,legacy_run_once:true,legacy_reinit_on:&["ownership","fow","kill_enemy"],legacy_description:"Position units on strategic positions on enemy route to objectives" },
    MissionDescriptor {kind:MissionKind::MoveUnitsToBetterPosition,key:"move_units_to_better_position",python_class:"MoveUnitsToBetterPosition",source:"state/ai/missions/decompiled_position_units.py",line:7,file_has_failure_marker:false,legacy_run_once:true,legacy_reinit_on:&[],legacy_description:"Move units in the back to better position" },
    MissionDescriptor {kind:MissionKind::ClearRailCut,key:"clear_rail_cut",python_class:"ClearRailCut",source:"state/ai/missions/decompiled_supply.py",line:8,file_has_failure_marker:false,legacy_run_once:false,legacy_reinit_on:&[],legacy_description:"Clear rail cut with a move" },
    MissionDescriptor {kind:MissionKind::OpportunisticAttack,key:"opportunistic_attack",python_class:"OpportunisticAttack",source:"state/ai/missions/decompiled_questionable.py",line:23,file_has_failure_marker:false,legacy_run_once:false,legacy_reinit_on:&[],legacy_description:"Opportunistic attack" },
    MissionDescriptor {kind:MissionKind::OpportunisticMoveAndAttack,key:"opportunistic_move_and_attack",python_class:"OpportunisticMoveAndAttack",source:"state/ai/missions/decompiled_questionable.py",line:48,file_has_failure_marker:false,legacy_run_once:false,legacy_reinit_on:&[],legacy_description:"Opportunistic move and attack" },
    MissionDescriptor {kind:MissionKind::AttackTargets,key:"attack_targets",python_class:"AttackTargets",source:"state/ai/missions/decompiled_objectives_capture.py",line:33,file_has_failure_marker:false,legacy_run_once:false,legacy_reinit_on:&["ownership","fow","kill_enemy"],legacy_description:"Attack enemy units on targets" },
    MissionDescriptor {kind:MissionKind::KillTargets,key:"kill_targets",python_class:"KillTargets",source:"state/ai/missions/decompiled_objectives_capture.py",line:56,file_has_failure_marker:false,legacy_run_once:false,legacy_reinit_on:&["ownership","fow","kill_enemy"],legacy_description:"Kill enemy units on targets" },
    MissionDescriptor {kind:MissionKind::TheaterAssetAttacks,key:"theater_asset_attacks",python_class:"TheaterAssetAttacks",source:"state/ai/missions/decompiled_attacks.py",line:8,file_has_failure_marker:false,legacy_run_once:false,legacy_reinit_on:&[],legacy_description:"Attack with theater assets" },
    MissionDescriptor {kind:MissionKind::EntrenchUnit,key:"entrench_unit",python_class:"EntrenchUnit",source:"state/ai/missions/decompiled_units.py",line:57,file_has_failure_marker:true,legacy_run_once:false,legacy_reinit_on:&["ownership"],legacy_description:"Entrench unit" },
    MissionDescriptor {kind:MissionKind::SetDefenseMarkers,key:"set_defense_markers",python_class:"SetDefenseMarkers",source:"state/ai/missions/decompiled_units.py",line:166,file_has_failure_marker:true,legacy_run_once:false,legacy_reinit_on:&[],legacy_description:"Set defense markers to units" },
    MissionDescriptor {kind:MissionKind::AddSecurityUnit,key:"add_security_unit",python_class:"AddSecurityUnit",source:"state/ai/missions/decompiled_units.py",line:124,file_has_failure_marker:true,legacy_run_once:false,legacy_reinit_on:&[],legacy_description:"Adds security unit on front line cover" },
    MissionDescriptor {kind:MissionKind::EmergencySupplyUnit,key:"emergency_supply_unit",python_class:"EmergencySupplyUnit",source:"state/ai/missions/decompiled_units.py",line:146,file_has_failure_marker:true,legacy_run_once:false,legacy_reinit_on:&[],legacy_description:"Emergency supply unit" },
    MissionDescriptor {kind:MissionKind::DeployHQ,key:"deploy_hq",python_class:"DeployHQ",source:"state/ai/missions/decompiled_hqs.py",line:14,file_has_failure_marker:true,legacy_run_once:false,legacy_reinit_on:&["ownership"],legacy_description:"Deploy disbanded HQs" },
    MissionDescriptor {kind:MissionKind::MoveHQ,key:"move_hq",python_class:"MoveHQ",source:"state/ai/missions/decompiled_hqs.py",line:42,file_has_failure_marker:true,legacy_run_once:false,legacy_reinit_on:&[],legacy_description:"Move HQ into better position" },
    MissionDescriptor {kind:MissionKind::ReorgTruck,key:"reorg_truck",python_class:"ReorgTruck",source:"state/ai/missions/decompiled_supply.py",line:53,file_has_failure_marker:false,legacy_run_once:false,legacy_reinit_on:&[],legacy_description:"Reorg not needed trucks" },
    MissionDescriptor {kind:MissionKind::DeployTruck,key:"deploy_truck",python_class:"DeployTruck",source:"state/ai/missions/decompiled_supply.py",line:92,file_has_failure_marker:false,legacy_run_once:false,legacy_reinit_on:&[],legacy_description:"Deploy not needed trucks" },
    MissionDescriptor {kind:MissionKind::CutEnemySupply,key:"cut_enemy_supply",python_class:"CutEnemySupply",source:"state/ai/missions/decompiled_supply.py",line:139,file_has_failure_marker:false,legacy_run_once:false,legacy_reinit_on:&[],legacy_description:"Cut enemy supply" },
    MissionDescriptor {kind:MissionKind::RepairBridge,key:"repair_bridge",python_class:"RepairBridge",source:"state/ai/missions/decompiled_bridges.py",line:7,file_has_failure_marker:false,legacy_run_once:false,legacy_reinit_on:&[],legacy_description:"Repairs bridge on AI supply network" },
    MissionDescriptor {kind:MissionKind::DestroyBridge,key:"destroy_bridge",python_class:"DestroyBridge",source:"state/ai/missions/decompiled_bridges.py",line:29,file_has_failure_marker:false,legacy_run_once:false,legacy_reinit_on:&[],legacy_description:"Destroy bridge on enemy route to the objective(s), to obstruct movement" },
    MissionDescriptor {kind:MissionKind::FixEntrenchedUnits,key:"fix_entrenched_units",python_class:"FixEntrenchedUnits",source:"state/ai/missions/decompiled_questionable.py",line:9,file_has_failure_marker:false,legacy_run_once:true,legacy_reinit_on:&[],legacy_description:"Set entrenched units to be not movable" },
];
impl MissionKind {
    pub fn from_config_key(key: &str) -> Option<Self> {
        REGISTERED_MISSIONS.iter().find(|d|d.key == key).map(|d|d.kind)
    }
    pub fn descriptor(self) -> Option<&'static MissionDescriptor> {
        REGISTERED_MISSIONS.iter().find(|d|d.kind==self)
    }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn registered_source_keys_unique() {
        let mut keys=std::collections::BTreeSet::new();
        for d in REGISTERED_MISSIONS {assert!(keys.insert(d.key)); assert_eq!(MissionKind::from_config_key(d.key),Some(d.kind));}
        assert_eq!(keys.len(),23);
    }
}
