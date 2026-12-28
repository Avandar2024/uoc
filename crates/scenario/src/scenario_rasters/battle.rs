//! Read-only campaign-backed roster inputs for the original battle model.
//! No campaign progress or mutable combat state belongs in this document.
mod branches;
mod cards;
mod map;
use super::ScenarioRasters;
use crate::{
    InitialHq, InitialUnit, RecoveryMovement, ScenarioDefinition, ScenarioImportError as Error,
    ScenarioParameters, ScenarioResult, terrain_supply::TerrainSupplyTable,
};
pub use branches::HqBranch;
pub use cards::{AssetCardReward, DeckReward};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use uoc_domain::{FactionId, HexId, HqId, ObjectiveId, ScenarioId, UnitId};
use uoc_spatial::legacy_grid::LegacyUv;

#[derive(Deserialize)]
struct Main {
    deployment: [bool; 2],
    weather_hint: Option<String>,
    env: Option<String>,
    theater_assets: [Vec<Asset>; 2],
    #[serde(default)]
    no_retreat_units: Vec<u32>,
    #[serde(default)]
    rearguard_units: Vec<u32>,
    #[serde(default)]
    elastic_defense_units: Vec<u32>,
    #[serde(default)]
    supply_dump_units: Vec<u32>,
}

#[derive(Deserialize)]
pub struct Asset {
    pub asset: String,
    pub uses_total: Option<u32>,
    pub uses_turn: u32,
}

#[derive(Deserialize)]
struct Identity {
    id: u32,
    #[serde(rename = "type")]
    tag: String,
}

#[derive(Deserialize)]
struct UnitType {
    nationality: String,
    equipment_q: u8,
    faction: String,
    movement: String,
    #[serde(rename = "move")]
    allowance: u16,
    equipment: Option<String>,
    #[serde(default = "default_max_spec")]
    max_spec: u16,
    #[serde(default = "default_max_st")]
    max_st: u16,
}

// Installed unit_types.pyc _unit_type_schema, offsets 186–360.
fn default_max_st() -> u16 {
    7
}

fn default_max_spec() -> u16 {
    3
}

#[derive(Deserialize)]
pub struct Specialist {
    pub idx: Option<u32>,
    #[serde(rename = "type")]
    pub tag: String,
    pub active: bool,
    pub captured: bool,
}

#[derive(Deserialize)]
struct Placement {
    id: u32,
    uv: [usize; 2],
    hq_id: Option<u32>,
    #[serde(rename = "type")]
    tag: Option<String>,
    act_st: u16,
    sup_st: u16,
    supply: u8,
    entr: u8,
    xp: u16,
    specs: Vec<Specialist>,
}

#[derive(Deserialize)]
struct HqType {
    faction: String,
}

#[derive(Deserialize)]
struct Nationality {
    parent_nationality: Option<String>,
}

pub struct RecoveryTerms {
    pub nationality: String,
    pub parent: Option<String>,
    pub equipment: Option<(String, std::num::NonZeroU8)>,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct PoolStock {
    pub delay: u8,
    pub nationality: String,
    pub quantity: std::num::NonZeroU32,
    pub equipment: Option<String>,
    pub spec: Option<String>,
}

#[derive(Deserialize)]
struct Headquarters {
    #[serde(default)]
    force_pool: Vec<PoolStock>,
    id: u32,
    uv: Option<[usize; 2]>,
    template: String,
    max_cp: i32,
    cp: Option<i32>,
    supply: u8,
    fixed_range: Option<u32>,
    branch_levels: BTreeMap<String, branches::Level>,
    branches: BTreeMap<String, Vec<branches::Term>>,
}

#[derive(Deserialize)]
struct Objective {
    id: u32,
    player_faction: String,
    primary: bool,
    model: ObjectiveModel,
    reward: Option<Reward>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ObjectiveModel {
    Take(Location),
    TakeHold(Location),
    UnitKill { unit_id: u32, turns: i32 },
}

#[derive(Deserialize)]
struct Location {
    uv: [usize; 2],
    turns: u32,
    hold: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reward {
    Token {
        token: String,
    },
    Prestige {
        prestige: u32,
    },
    HqUpgrade,
    Supply {
        orig_supply: Option<u8>,
    },
    Specialist {
        spec_type: String,
    },
    Card {
        card_type: String,
        unit_id: Option<u32>,
    },
    // Only the trusted catalog resolver may populate these fields.
    #[serde(skip)]
    DeckCard(DeckReward),
    #[serde(skip)]
    Truck,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalCondition {
    UnitKill,
    Capture,
    ThroughEnd,
    Rounds(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectiveRule {
    pub deadline: u32,
    pub condition: GoalCondition,
    pub reward: Option<Reward>,
}

pub struct Strength {
    pub campaign_identity: bool,
    pub max_steps: Option<u16>,
    pub active: u16,
    pub suppressed: u16,
    pub supply: u8,
    pub experience: u16,
    pub entrenchment: u8,
    pub movement: u16,
    pub max_specialists: u16,
    pub specialists: Vec<Specialist>,
}

pub struct CommandTerm {
    pub branch: HqBranch,
    pub hq: HqId,
    pub action: String,
    pub level: u8,
    pub suppressed: u8,
    pub required: u8,
    pub cost: u16,
}

#[derive(Clone, Copy, Debug)]
pub enum ObjectiveTarget {
    Location(HexId),
    Unit(UnitId),
}

pub struct BattleDocument {
    pub recovery_terms: BTreeMap<UnitId, RecoveryTerms>,
    pub pools: BTreeMap<HqId, Vec<PoolStock>>,
    pub scenario: ScenarioDefinition,
    pub strengths: BTreeMap<UnitId, Strength>,
    pub ranges: BTreeMap<HqId, Option<u32>>,
    pub terms: Vec<CommandTerm>,
    /// Active and suppressed levels for every HQ branch.
    pub branch_levels: BTreeMap<HqId, BTreeMap<HqBranch, (u8, u8)>>,
    pub assets: BTreeMap<FactionId, Vec<Asset>>,
    pub objective_rules: BTreeMap<ObjectiveId, ObjectiveRule>,
    pub objectives: BTreeMap<ObjectiveId, (ObjectiveTarget, FactionId, bool)>,
    pub defenses: BTreeMap<UnitId, uoc_domain::ActionKind>,
    pub dumps: BTreeSet<UnitId>,
}

fn invalid(reason: &'static str) -> Error {
    Error::InvalidData { reason }
}

fn read<T: serde::de::DeserializeOwned>(path: PathBuf) -> ScenarioResult<T> {
    let text = std::fs::read_to_string(&path).map_err(|source| Error::Io { path, source })?;
    Ok(serde_yaml_ng::from_str(&text)?)
}

fn catalog<T: serde::de::DeserializeOwned>(
    root: &Path,
    group: &str,
    tag: &str,
) -> ScenarioResult<T> {
    if tag.is_empty()
        || !tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(invalid("invalid entity type identifier"));
    }
    read(root.join(group).join(format!("{tag}.yml")))
}

impl ScenarioRasters {
    /// The caller selects the effective entity_types directory. Campaign identity
    /// rows come from the parent of scenarios/, never from a player command.
    pub fn load_battle(
        &self,
        id: ScenarioId,
        table: &TerrainSupplyTable,
        entity_types: &Path,
    ) -> ScenarioResult<BattleDocument> {
        self.load_segment_battle(id, table, entity_types, &Default::default())
    }

    pub fn load_segment_battle(
        &self,
        id: ScenarioId,
        table: &TerrainSupplyTable,
        entity_types: &Path,
        upgrades: &crate::campaign_route::SegmentUnits,
    ) -> ScenarioResult<BattleDocument> {
        use uoc_domain::ActionKind::{ElasticDefense, NoRetreat, Rearguard};
        let root = &self.scenario_root;
        let campaign = root
            .parent()
            .filter(|p| p.ends_with("scenarios"))
            .and_then(Path::parent)
            .ok_or_else(|| invalid("expected campaign scenario directory"))?;
        let main: Main = read(root.join("main.yml"))?;
        let grid = self.terrain.grid();
        let cell = |[u, v]: [usize; 2]| -> ScenarioResult<HexId> {
            let h = grid.id(LegacyUv { u, v })?;
            if !self.control.playable_hexes.contains(&h) {
                return Err(invalid("placement outside playable map"));
            }
            Ok(h)
        };
        let faction = |name: &str| {
            self.phase_factions
                .get(name)
                .copied()
                .ok_or_else(|| invalid("unknown roster faction"))
        };
        let objects = self.load_initial_objects(table)?;
        let map = self.battle_map(table, &objects)?;
        let nationalities: BTreeMap<String, Nationality> =
            read(entity_types.join("nationalities.yml"))?;
        let mut recovery_terms = BTreeMap::new();
        let mut pools = BTreeMap::new();
        let mut hqs = Vec::new();
        let mut ranges = BTreeMap::new();
        let mut terms = Vec::new();
        let mut branch_levels = BTreeMap::new();
        for h in read::<Vec<Headquarters>>(root.join("hqs.yml"))? {
            let ty: HqType = catalog(entity_types, "hq_types", &h.template)?;
            let hq = HqId(h.id);
            if h.force_pool.iter().any(|row| {
                row.nationality.is_empty()
                    || row.equipment.is_some() == row.spec.is_some()
                    || row
                        .equipment
                        .as_ref()
                        .or(row.spec.as_ref())
                        .is_some_and(String::is_empty)
            }) {
                return Err(invalid("invalid HQ force pool row"));
            }
            pools.insert(hq, h.force_pool);
            ranges.insert(hq, h.fixed_range);
            branch_levels.insert(hq, branches::roster(&h.branch_levels)?);
            terms.extend(branches::command_terms(hq, h.branch_levels, h.branches)?);
            hqs.push(InitialHq {
                id: hq,
                faction: faction(&ty.faction)?,
                at: h.uv.map(cell).transpose()?,
                supply: h.supply,
                max_cp: h.max_cp,
                cp: h.cp.unwrap_or(h.max_cp),
                motor_pool_branch: None,
                motor_pool_flag: false,
            });
        }
        let mut identities = BTreeMap::new();
        for identity in read::<Vec<Identity>>(campaign.join("units.yml"))? {
            let model = upgrades
                .model(UnitId(identity.id))
                .map(str::to_owned)
                .unwrap_or(identity.tag);
            if identities.insert(identity.id, model).is_some() {
                return Err(invalid("duplicate campaign unit identity"));
            }
        }
        let mut defenses = BTreeMap::new();
        for (ids, order) in [
            (main.no_retreat_units, NoRetreat),
            (main.rearguard_units, Rearguard),
            (main.elastic_defense_units, ElasticDefense),
        ] {
            for raw in ids {
                if defenses.insert(UnitId(raw), order).is_some() {
                    return Err(invalid("conflicting unit defense orders"));
                }
            }
        }
        let mut strengths = BTreeMap::new();
        let mut units = Vec::new();
        let mut types = BTreeMap::<String, UnitType>::new();
        let mut occupied = BTreeSet::new();
        for row in read::<Vec<Placement>>(root.join("units.yml"))? {
            let unit = UnitId(row.id);
            let tag = row
                .tag
                .or_else(|| identities.get(&row.id).cloned())
                .ok_or_else(|| invalid("unit missing campaign identity"))?;
            if !types.contains_key(&tag) {
                types.insert(tag.clone(), catalog(entity_types, "unit_types", &tag)?);
            }
            let ty = types
                .get(&tag)
                .ok_or_else(|| invalid("missing unit type"))?;
            let equipment = match (&ty.equipment, ty.equipment_q) {
                (None, 0) => None,
                (Some(tag), q @ (1 | 2)) if !tag.is_empty() && tag != "infantry" => Some((
                    tag.clone(),
                    std::num::NonZeroU8::new(q).ok_or_else(|| invalid("zero equipment count"))?,
                )),
                _ => return Err(invalid("invalid unit recovery equipment")),
            };
            if let Some(nat) = nationalities.get(&ty.nationality) {
                recovery_terms.insert(
                    unit,
                    RecoveryTerms {
                        nationality: ty.nationality.clone(),
                        parent: nat.parent_nationality.clone(),
                        equipment,
                    },
                );
            }
            let at = cell(row.uv)?;
            let side = faction(&ty.faction)?;
            if !(1..=7).contains(&ty.max_st) || !(1..=3).contains(&ty.max_spec) {
                return Err(invalid("unit capacity outside catalog range"));
            }
            let max_specialists = ty.max_spec;
            let hq = row.hq_id.filter(|id| *id != 0).map(HqId);
            if row.id == 0
                || uoc_domain::SupplyLevel::checked(row.supply).is_none()
                || uoc_domain::UnitExperience::checked(row.xp).is_none()
                || row.entr > uoc_domain::MAX_ENTRENCHMENT
                || (row.act_st == 0 && row.sup_st == 0)
            {
                return Err(invalid("invalid unit identity or counters"));
            }
            if !occupied.insert(at) {
                return Err(invalid("multiple units occupy the same starting hex"));
            }
            match map.land_sea(at) {
                Some(uoc_spatial::LandSea::Land) => {}
                Some(uoc_spatial::LandSea::Sea) => return Err(invalid("unit placed at sea")),
                None => return Err(invalid("unit placement has unknown terrain")),
            }
            if hq.is_some_and(|h| !hqs.iter().any(|x| x.id == h && x.faction == side)) {
                return Err(invalid("missing unit HQ or mismatched HQ faction"));
            }
            if row.specs.len() > usize::from(max_specialists) {
                return Err(invalid("unit specialist roster exceeds capacity"));
            }
            let mut keys = BTreeSet::new();
            for spec in &row.specs {
                if spec.tag.is_empty() || spec.idx.is_some_and(|k| !keys.insert(k)) {
                    return Err(invalid("invalid specialist identity"));
                }
            }
            let campaign_identity = identities.get(&row.id) == Some(&tag);
            units.push(InitialUnit {
                legacy_id: unit,
                faction: side,
                hq,
                at,
                type_name: tag,
                recovery_movement: Some(if ty.movement == "mountain" {
                    RecoveryMovement::Mountain
                } else {
                    RecoveryMovement::Other
                }),
                has_equipment: ty.equipment.is_some(),
                has_defense_flag: defenses.contains_key(&unit),
            });
            strengths.insert(
                unit,
                Strength {
                    campaign_identity,
                    max_steps: Some(ty.max_st),
                    active: row.act_st,
                    suppressed: row.sup_st,
                    supply: row.supply,
                    experience: row.xp,
                    entrenchment: row.entr,
                    movement: ty.allowance,
                    max_specialists,
                    specialists: row.specs,
                },
            );
        }
        let mut objectives = BTreeMap::new();
        let mut objective_rules = BTreeMap::new();
        let mut objective_ids = BTreeSet::new();
        for obj in read::<Vec<Objective>>(root.join("objectives.yml"))? {
            let key = ObjectiveId(obj.id);
            if !objective_ids.insert(key) {
                return Err(invalid("duplicate objective identity"));
            }
            let player = faction(&obj.player_faction)?;
            let (target, deadline, condition) = match obj.model {
                ObjectiveModel::Take(loc) if matches!(loc.hold, None | Some(0)) => (
                    ObjectiveTarget::Location(cell(loc.uv)?),
                    loc.turns,
                    GoalCondition::Capture,
                ),
                ObjectiveModel::TakeHold(loc) => {
                    let condition = match loc.hold {
                        Some(-1) => GoalCondition::ThroughEnd,
                        Some(n) if n > 0 => GoalCondition::Rounds(n as u32),
                        _ => return Err(invalid("unsupported objective timer")),
                    };
                    (
                        ObjectiveTarget::Location(cell(loc.uv)?),
                        loc.turns,
                        condition,
                    )
                }
                ObjectiveModel::UnitKill { unit_id, turns } => {
                    let unit = UnitId(unit_id);
                    if !units
                        .iter()
                        .any(|u| u.legacy_id == unit && u.faction != player)
                    {
                        return Err(invalid("invalid unit kill target"));
                    }
                    let deadline = match turns {
                        -1 => self.base_num_turns.get(),
                        n if n > 0 => n as u32,
                        _ => return Err(invalid("invalid unit kill deadline")),
                    };
                    (
                        ObjectiveTarget::Unit(unit),
                        deadline,
                        GoalCondition::UnitKill,
                    )
                }
                _ => return Err(invalid("unsupported objective model or timer")),
            };
            let reward = obj.reward;
            if matches!(reward, Some(Reward::Prestige { prestige: 0 })) {
                return Err(invalid("invalid prestige reward"));
            }
            let reward = match reward {
                Some(Reward::Card { card_type, unit_id }) => {
                    let resolved = cards::resolve_card(
                        entity_types,
                        campaign,
                        &identities,
                        &obj.player_faction,
                        card_type,
                        unit_id,
                    )?;
                    if matches!(resolved, Reward::DeckCard(_)) && player != self.turn_sequence[0] {
                        return Err(invalid("objective card requires the first faction's deck"));
                    }
                    Some(resolved)
                }
                other => other,
            };
            if deadline == 0 {
                return Err(invalid("objective deadline must be positive"));
            }
            objective_rules.insert(
                key,
                ObjectiveRule {
                    deadline,
                    condition,
                    reward,
                },
            );
            objectives.insert(key, (target, player, obj.primary));
        }
        // Scenario flags can refer to campaign units that have no starting placement.
        let mut dumps = BTreeSet::new();
        for raw in main.supply_dump_units {
            let id = UnitId(raw);
            if strengths.contains_key(&id) {
                dumps.insert(id);
            } else if !identities.contains_key(&raw) {
                return Err(invalid("unknown supply dump unit"));
            }
        }
        let phase = self.load_phase_supply()?;
        let scenario = ScenarioDefinition {
            id,
            map_name: self.map_name.clone(),
            map,
            turn_sequence: self.turn_sequence.to_vec(),
            playable_hexes: self.control.playable_hexes.clone(),
            initial_ownership: self.control.ownership.clone(),
            initial_fow: BTreeMap::new(),
            deployment_enabled: self
                .turn_sequence
                .into_iter()
                .zip(main.deployment)
                .collect(),
            initial_units: units,
            initial_hqs: hqs,
            initial_supply_hubs: Some(self.load_supply_hubs()?),
            initial_supply_sources: Some(self.load_supply_sources()?),
            initial_truck_queues: phase.iter().map(|(&f, p)| (f, p.trucks.clone())).collect(),
            initial_supply_values: phase.iter().map(|(&f, p)| (f, p.supply_value)).collect(),
            initial_map_objects: Some(objects),
            variants: Vec::new(),
            balance: ScenarioParameters {
                base_num_turns: self.base_num_turns.get(),
                weather_hint: main.weather_hint,
                environment: main.env,
                raw_config_ref: None,
            },
        };
        scenario.validate()?;
        Ok(BattleDocument {
            scenario,
            strengths,
            ranges,
            terms,
            branch_levels,
            defenses,
            objectives,
            objective_rules,
            pools,
            recovery_terms,
            assets: self
                .turn_sequence
                .into_iter()
                .zip(main.theater_assets)
                .collect(),
            dumps,
        })
    }
}
