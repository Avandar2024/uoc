//! Read-only campaign-backed roster inputs for the original battle model.
//! No campaign progress or mutable combat state belongs in this document.
mod cards;
pub use cards::{AssetCardReward, DeckReward};
use super::ScenarioRasters;
use crate::{
    InitialHq, InitialUnit, RecoveryMovement, ScenarioDefinition, ScenarioImportError as Error,
    ScenarioParameters, ScenarioResult, terrain_supply::TerrainSupplyTable,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use uoc_domain::{FactionId, HexEdge, HexId, HqId, ObjectiveId, ScenarioId, UnitId};
use uoc_spatial::{HexCoord, HexMap, TerrainCell, legacy_grid::LegacyUv};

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
    faction: String,
    movement: String,
    #[serde(rename = "move")]
    allowance: u16,
    equipment: Option<String>,
    max_spec: Option<u16>,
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
struct Level {
    level: u8,
    suppressed: u8,
}

#[derive(Deserialize)]
struct Term {
    action: String,
    level: u8,
    cost: u16,
}

#[derive(Deserialize)]
struct Headquarters {
    id: u32,
    uv: Option<[usize; 2]>,
    template: String,
    max_cp: i32,
    cp: Option<i32>,
    supply: u8,
    fixed_range: Option<u32>,
    branch_levels: BTreeMap<String, Level>,
    branches: BTreeMap<String, Vec<Term>>,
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
    Prestige { prestige: u32 },
    HqUpgrade,
    Supply { orig_supply: Option<u8> },
    Specialist { spec_type: String },
    Card { card_type: String, unit_id: Option<u32> },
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
    pub hq: HqId,
    pub action: String,
    pub level: u8,
    pub required: u8,
    pub cost: u16,
}

#[derive(Clone, Copy, Debug)]
pub enum ObjectiveTarget {
    Location(HexId),
    Unit(UnitId),
}

pub struct BattleDocument {
    pub scenario: ScenarioDefinition,
    pub strengths: BTreeMap<UnitId, Strength>,
    pub ranges: BTreeMap<HqId, Option<u32>>,
    pub terms: Vec<CommandTerm>,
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

fn catalog<T: serde::de::DeserializeOwned>(root: &Path, group: &str, tag: &str) -> ScenarioResult<T> {
    if tag.is_empty() || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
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
        use uoc_domain::ActionKind::{ElasticDefense, NoRetreat, Rearguard};
        let root = &self.scenario_root;
        let campaign = root.parent().filter(|p| p.ends_with("scenarios"))
            .and_then(Path::parent).ok_or_else(|| invalid("expected campaign scenario directory"))?;
        let main: Main = read(root.join("main.yml"))?;
        let grid = self.terrain.grid();
        let cell = |[u, v]: [usize; 2]| -> ScenarioResult<HexId> {
            let h = grid.id(LegacyUv { u, v })?;
            if !self.control.playable_hexes.contains(&h) {
                return Err(invalid("placement outside playable map"));
            }
            Ok(h)
        };
        let faction = |name: &str| self.phase_factions.get(name).copied()
            .ok_or_else(|| invalid("unknown roster faction"));
        let mut cells = BTreeMap::new();
        let mut edges = BTreeMap::new();
        let (width, height) = grid.shape();
        for u in 0..width {
            for v in 0..height {
                let hex = grid.id(LegacyUv { u, v })?;
                let coord = HexCoord {
                    u: i32::try_from(u).map_err(|_| invalid("map width overflow"))?,
                    v: i32::try_from(v).map_err(|_| invalid("map height overflow"))?,
                };
                let terrain_tag = format!("legacy:{}", self.terrain.resolved_code_at(hex)?);
                cells.insert(hex, TerrainCell {
                    id: hex, coord, terrain_tag, land_sea: self.land_sea_at(table, hex)?, elevation: 0,
                });
                for to in grid.neighbors(hex)?.into_iter().flatten().filter(|to| hex < *to) {
                    let edge = HexEdge::new(hex, to).ok_or_else(|| invalid("invalid map edge"))?;
                    edges.insert(edge, Default::default());
                }
            }
        }
        let map = HexMap::from_parts(cells, edges).map_err(|_| invalid("inconsistent map geometry"))?;
        let mut hqs = Vec::new();
        let mut ranges = BTreeMap::new();
        let mut terms = Vec::new();
        for h in read::<Vec<Headquarters>>(root.join("hqs.yml"))? {
            let ty: HqType = catalog(entity_types, "hq_types", &h.template)?;
            let hq = HqId(h.id);
            ranges.insert(hq, h.fixed_range);
            for (name, actions) in h.branches {
                let branch = h.branch_levels.get(&name).ok_or_else(|| invalid("missing HQ branch level"))?;
                for term in actions {
                    terms.push(CommandTerm {
                        hq, action: term.action, level: branch.level.saturating_sub(branch.suppressed),
                        required: term.level, cost: term.cost,
                    });
                }
            }
            hqs.push(InitialHq {
                id: hq, faction: faction(&ty.faction)?, at: h.uv.map(cell).transpose()?,
                supply: h.supply, max_cp: h.max_cp, cp: h.cp.unwrap_or(h.max_cp),
                motor_pool_branch: None, motor_pool_flag: false,
            });
        }
        let mut identities = BTreeMap::new();
        for identity in read::<Vec<Identity>>(campaign.join("units.yml"))? {
            if identities.insert(identity.id, identity.tag).is_some() {
                return Err(invalid("duplicate campaign unit identity"));
            }
        }
        let mut defenses = BTreeMap::new();
        for (ids, order) in [(main.no_retreat_units, NoRetreat), (main.rearguard_units, Rearguard),
            (main.elastic_defense_units, ElasticDefense)] {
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
            let tag = row.tag.or_else(|| identities.get(&row.id).cloned())
                .ok_or_else(|| invalid("unit missing campaign identity"))?;
            if !types.contains_key(&tag) {
                types.insert(tag.clone(), catalog(entity_types, "unit_types", &tag)?);
            }
            let ty = types.get(&tag).ok_or_else(|| invalid("missing unit type"))?;
            let at = cell(row.uv)?;
            let side = faction(&ty.faction)?;
            // Omitted capacity certifies no spare slots for the original model.
            let max_specialists = ty.max_spec.unwrap_or(
                u16::try_from(row.specs.len()).map_err(|_| invalid("specialist roster overflow"))?,
            );
            let hq = row.hq_id.filter(|id| *id != 0).map(HqId);
            if row.id == 0 || row.supply > 3 || row.xp > 399 || row.entr > 2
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
            units.push(InitialUnit {
                legacy_id: unit, faction: side, hq, at, type_name: tag,
                recovery_movement: Some(if ty.movement == "mountain" {
                    RecoveryMovement::Mountain
                } else { RecoveryMovement::Other }),
                has_equipment: ty.equipment.is_some(),
                has_defense_flag: defenses.contains_key(&unit),
            });
            strengths.insert(unit, Strength {
                active: row.act_st, suppressed: row.sup_st, supply: row.supply,
                experience: row.xp, entrenchment: row.entr, movement: ty.allowance, max_specialists,
                specialists: row.specs,
            });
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
                ObjectiveModel::Take(loc) if matches!(loc.hold, None | Some(0)) =>
                    (ObjectiveTarget::Location(cell(loc.uv)?), loc.turns, GoalCondition::Capture),
                ObjectiveModel::TakeHold(loc) => {
                    let condition = match loc.hold {
                        Some(-1) => GoalCondition::ThroughEnd,
                        Some(n) if n > 0 => GoalCondition::Rounds(n as u32),
                        _ => return Err(invalid("unsupported objective timer")),
                    };
                    (ObjectiveTarget::Location(cell(loc.uv)?), loc.turns, condition)
                }
                ObjectiveModel::UnitKill { unit_id, turns } => {
                    let unit = UnitId(unit_id);
                    if !units.iter().any(|u| u.legacy_id == unit && u.faction != player) {
                        return Err(invalid("invalid unit kill target"));
                    }
                    let deadline = match turns {
                        -1 => self.base_num_turns.get(),
                        n if n > 0 => n as u32,
                        _ => return Err(invalid("invalid unit kill deadline")),
                    };
                    (ObjectiveTarget::Unit(unit), deadline, GoalCondition::UnitKill)
                }
                _ => return Err(invalid("unsupported objective model or timer")),
            };
            let reward = obj.reward;
            if matches!(reward, Some(Reward::Prestige { prestige: 0 })) {
                return Err(invalid("invalid prestige reward"));
            }
            let reward = match reward {
                Some(Reward::Card { card_type, unit_id }) => {
                    let resolved = cards::resolve_card(entity_types, campaign, &identities,
                        &obj.player_faction, card_type, unit_id)?;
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
            objective_rules.insert(key, ObjectiveRule {
                deadline, condition, reward,
            });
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
            id, map_name: self.map_name.clone(), map, turn_sequence: self.turn_sequence.to_vec(),
            playable_hexes: self.control.playable_hexes.clone(),
            initial_ownership: self.control.ownership.clone(),
            initial_fow: BTreeMap::new(),
            deployment_enabled: self.turn_sequence.into_iter().zip(main.deployment).collect(),
            initial_units: units, initial_hqs: hqs,
            initial_supply_hubs: Some(self.load_supply_hubs()?),
            initial_supply_sources: Some(self.load_supply_sources()?),
            initial_truck_queues: phase.iter().map(|(&f, p)| (f, p.trucks.clone())).collect(),
            initial_supply_values: phase.iter().map(|(&f, p)| (f, p.supply_value)).collect(),
            initial_map_objects: Some(self.load_initial_objects(table)?),
            variants: Vec::new(),
            balance: ScenarioParameters {
                base_num_turns: self.base_num_turns.get(), weather_hint: main.weather_hint,
                environment: main.env, raw_config_ref: None,
            },
        };
        scenario.validate()?;
        Ok(BattleDocument {
            scenario, strengths, ranges, terms, defenses, objectives, objective_rules,
            assets: self.turn_sequence.into_iter().zip(main.theater_assets).collect(),
            dumps,
        })
    }
}
