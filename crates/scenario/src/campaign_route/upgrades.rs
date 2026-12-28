//! Explicit segment overrides. Source: campaign_doc.py:382-402,
//! segments.py:181-185 and campaign.py:1086-1112.
use super::*;
use std::collections::BTreeMap;
use uoc_domain::UnitId;

#[derive(Default, Debug)]
pub struct SegmentUnits {
    models: BTreeMap<UnitId, String>,
    transfers: Vec<(UnitId, UnitId, String)>,
}

#[derive(Deserialize)]
struct Identity {
    id: u32,
    #[serde(rename = "type")]
    model: String,
}

#[derive(Deserialize)]
struct Type {
    nationality: String,
}

impl SegmentUnits {
    pub fn model(&self, id: UnitId) -> Option<&str> {
        self.models.get(&id).map(String::as_str)
    }

    pub fn transfers(&self) -> impl Iterator<Item = (UnitId, UnitId, &str)> {
        self.transfers.iter().map(|(a, b, m)| (*a, *b, m.as_str()))
    }

    pub fn load(
        source: &Path,
        directory: &Path,
        front: &str,
        segment: &str,
    ) -> ScenarioResult<Self> {
        if !tag(front)
            || !tag(segment)
            || directory.as_os_str().is_empty()
            || !directory
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(invalid());
        }
        let root = source.canonicalize().map_err(|source_err| Error::Io {
            path: source.to_owned(),
            source: source_err,
        })?;
        let campaign = root.join(directory);
        let file = campaign
            .join("fronts")
            .join(front)
            .join("segments")
            .join(segment)
            .join("unit_types.yml");
        if !file.try_exists().map_err(|source| Error::Io {
            path: file.clone(),
            source,
        })? {
            return Ok(Self::default());
        }
        let map: serde_yaml_ng::Mapping = serde_yaml_ng::from_str(&read(&root, &file)?)?;
        let rows: Vec<Identity> =
            serde_yaml_ng::from_str(&read(&root, &campaign.join("units.yml"))?)?;
        let mut base = BTreeMap::new();
        for row in rows {
            if !tag(&row.model) || base.insert(row.id, row.model).is_some() {
                return Err(invalid());
            }
        }
        let nationality = |model: &str| -> ScenarioResult<String> {
            let file = root
                .join("_packages/base/data/entity_types/unit_types")
                .join(format!("{model}.yml"));
            Ok(serde_yaml_ng::from_str::<Type>(&read(&root, &file)?)?.nationality)
        };
        let mut output = Self::default();
        for (&id, model) in &base {
            let replacement = map
                .get(serde_yaml_ng::Value::from(id))
                .or_else(|| map.get(model));
            if let Some(value) = replacement.and_then(|x| x.as_str()) {
                if !tag(value) {
                    return Err(invalid());
                }
                output.models.insert(UnitId(id), value.to_owned());
            }
        }
        for (key, value) in map {
            match (key.as_u64(), value.as_u64()) {
                (Some(from), Some(to)) if from != to => {
                    let from = u32::try_from(from).map_err(|_| invalid())?;
                    let to = u32::try_from(to).map_err(|_| invalid())?;
                    let (Some(a), Some(b)) = (base.get(&from), base.get(&to)) else {
                        continue;
                    };
                    if nationality(a)? == nationality(b)? {
                        let target = output.model(UnitId(to)).unwrap_or(b).to_owned();
                        output.transfers.push((UnitId(from), UnitId(to), target));
                    }
                }
                (Some(_), Some(_)) => {}
                _ if (key.is_string() || key.is_u64()) && value.is_string() => {}
                _ => return Err(invalid()),
            }
        }
        Ok(output)
    }
}
