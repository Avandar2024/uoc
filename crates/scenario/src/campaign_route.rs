//! Input only. A local host explicitly selects segments in play order.
mod upgrades;
use crate::{ScenarioImportError as Error, ScenarioResult};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    path::{Component, Path},
};
pub use upgrades::SegmentUnits;

#[derive(Deserialize)]
struct Main {
    prestige: Option<u32>,
    #[serde(default)]
    persistent_hqs: Vec<u32>,
    player_faction: String,
}
#[derive(Deserialize)]
struct Segment {
    situations: Vec<Vec<String>>,
}

pub struct CampaignRoute {
    pub segment_units: std::collections::BTreeMap<usize, SegmentUnits>,
    pub starting_prestige: Option<u32>,
    pub persistent_hqs: BTreeSet<uoc_domain::HqId>,
    /// Zero-based situation indices starting a subsequent selected segment.
    pub segment_starts: BTreeSet<usize>,
    pub player_faction: String,
    pub situations: Vec<Vec<String>>,
}

fn invalid() -> Error {
    Error::InvalidData {
        reason: "invalid or unsupported campaign route",
    }
}
fn tag(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}
fn read(root: &Path, file: &Path) -> ScenarioResult<String> {
    let io = |source| Error::Io {
        path: file.to_owned(),
        source,
    };
    let resolved = file.canonicalize().map_err(io)?;
    if !resolved.starts_with(root) {
        return Err(invalid());
    }
    Ok(std::fs::read_to_string(resolved).map_err(io)?)
}
impl CampaignRoute {
    pub fn load(source: &Path, directory: &Path, segments: &[String]) -> ScenarioResult<Self> {
        if directory.as_os_str().is_empty()
            || !directory
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(invalid());
        }
        let source = source.canonicalize().map_err(|err| Error::Io {
            path: source.to_owned(),
            source: err,
        })?;
        let root = source.join(directory);
        let main: Main = serde_yaml_ng::from_str(&read(&source, &root.join("main.yml"))?)?;
        let mut persistent_hqs = BTreeSet::new();
        for raw in main.persistent_hqs {
            if !persistent_hqs.insert(uoc_domain::HqId(raw)) {
                return Err(invalid());
            }
        }
        let mut segment_units = std::collections::BTreeMap::new();
        let mut segment_starts = BTreeSet::new();
        let mut situations = Vec::new();
        let mut seen = BTreeSet::new();
        for spec in segments {
            let (front, segment) = spec.split_once('/').ok_or_else(invalid)?;
            if !tag(front) || !tag(segment) {
                return Err(invalid());
            }
            let file = root
                .join("fronts")
                .join(front)
                .join("segments")
                .join(segment)
                .join("data.yml");
            let data: Segment = serde_yaml_ng::from_str(&read(&source, &file)?)?;
            if data.situations.is_empty() {
                return Err(invalid());
            }
            if !situations.is_empty() {
                segment_starts.insert(situations.len());
            }
            segment_units.insert(
                situations.len(),
                SegmentUnits::load(&source, directory, front, segment)?,
            );
            for group in data.situations {
                if group.is_empty()
                    || group
                        .iter()
                        .any(|name| !tag(name) || !seen.insert(name.clone()))
                {
                    return Err(invalid());
                }
                situations.push(group);
            }
        }
        if situations.is_empty() {
            return Err(invalid());
        }
        Ok(Self {
            segment_units,
            starting_prestige: main.prestige,
            persistent_hqs,
            segment_starts,
            player_faction: main.player_faction,
            situations,
        })
    }
}

/// Cross-battle input only. No hexes, orders, movement or hidden contacts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReturningUnit {
    pub model: String,
    pub steps: u16,
    pub experience: u16,
    pub specialists: Vec<(String, bool)>,
}
pub type ReturningRoster = std::collections::BTreeMap<uoc_domain::UnitId, ReturningUnit>;

pub type BranchLevels =
    std::collections::BTreeMap<crate::scenario_rasters::battle::HqBranch, (u8, u8)>;
pub type ReturningHqs = std::collections::BTreeMap<uoc_domain::HqId, BranchLevels>;

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct ReturningForces {
    pub tokens: BTreeSet<String>,
    pub units: ReturningRoster,
    pub hqs: ReturningHqs,
}

#[derive(Deserialize)]
struct Conference {
    tracks: std::collections::BTreeMap<String, Track>,
}
#[derive(Deserialize)]
pub struct Track {
    pub default_segment: String,
    pub alternatives: Vec<Alternative>,
}
#[derive(Deserialize)]
pub struct Alternative {
    pub segment: String,
    pub cost: u32,
    #[serde(default)]
    pub reward: u32,
    pub tokens: Vec<(String, String)>,
}

impl CampaignRoute {
    /// Resolve only the track entered from the last played segment.
    pub fn track(
        source: &Path,
        directory: &Path,
        front: &str,
        conference: &str,
        previous: &str,
    ) -> ScenarioResult<Track> {
        if !tag(front)
            || !tag(conference)
            || !tag(previous)
            || !directory
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(invalid());
        }
        let root = source.canonicalize().map_err(|err| Error::Io {
            path: source.to_owned(),
            source: err,
        })?;
        let file = root
            .join(directory)
            .join("fronts")
            .join(front)
            .join("conferences")
            .join(format!("{conference}.yml"));
        let mut doc: Conference = serde_yaml_ng::from_str(&read(&root, &file)?)?;
        let track = doc.tracks.remove(previous).ok_or_else(invalid)?;
        let mut seen = BTreeSet::from([track.default_segment.clone()]);
        if !tag(&track.default_segment)
            || track
                .alternatives
                .iter()
                .any(|a| !tag(&a.segment) || !seen.insert(a.segment.clone()))
        {
            return Err(invalid());
        }
        Ok(track)
    }
    pub fn next_segment(
        source: &Path,
        directory: &Path,
        front: &str,
        segment: &str,
    ) -> ScenarioResult<Vec<Vec<String>>> {
        if !tag(front)
            || !tag(segment)
            || !directory
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(invalid());
        }
        let root = source.canonicalize().map_err(|err| Error::Io {
            path: source.to_owned(),
            source: err,
        })?;
        let file = root
            .join(directory)
            .join("fronts")
            .join(front)
            .join("segments")
            .join(segment)
            .join("data.yml");
        let doc: Segment = serde_yaml_ng::from_str(&read(&root, &file)?)?;
        let mut seen = BTreeSet::new();
        if doc
            .situations
            .iter()
            .any(|g| g.is_empty() || g.iter().any(|s| !tag(s) || !seen.insert(s)))
        {
            return Err(invalid());
        }
        Ok(doc.situations)
    }
}
