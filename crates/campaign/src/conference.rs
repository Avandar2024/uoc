//! Single-front local route. The host supplies the ordered conference tags.
use super::*;
use uoc_scenario::campaign_route::Track;

pub struct ConferenceInput<'a> {
    pub front: &'a str,
    pub tag: &'a str,
    pub track: &'a Track,
    pub starting_prestige: u32,
    pub names: &'a BTreeMap<ScenarioId, String>,
    pub played: &'a BTreeSet<String>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub segment: String,
    pub cost: u32,
    pub affordable: bool,
}

impl CampaignState {
    pub fn balance(&self, initial: u32) -> CampaignResult<i64> {
        self.prestige_by_faction
            .get(&self.player)
            .and_then(|p| p.checked_add(i64::from(initial)))
            .and_then(|p| p.checked_sub(self.spent))
            .ok_or(CampaignError::InvalidProgression)
    }

    pub fn plans(&self, input: &ConferenceInput<'_>) -> CampaignResult<Vec<Plan>> {
        if self.phase != CampaignPhase::Won || self.conferences.iter().any(|c| c.tag == input.tag) {
            return Err(CampaignError::InvalidProgression);
        }
        let available = self.balance(input.starting_prestige)?;
        let mut plans = vec![Plan {
            segment: input.track.default_segment.clone(),
            cost: 0,
            affordable: true,
        }];
        for alt in &input.track.alternatives {
            if !alt.tokens.iter().any(|(source, token)| {
                if source == "__segment" {
                    return input.played.contains(token);
                }
                self.tokens.iter().any(|(id, earned)| {
                    input.names.get(id) == Some(source) && earned.contains(token)
                })
            }) {
                continue;
            }
            if alt.reward != 0 {
                return Err(CampaignError::NotImplemented);
            }
            let plan = Plan {
                segment: alt.segment.clone(),
                cost: alt.cost,
                affordable: i64::from(alt.cost) <= available,
            };
            if alt.cost == 0 {
                plans[0] = plan;
            } else {
                plans.push(plan);
            }
        }
        Ok(plans)
    }

    pub fn approve(
        &mut self,
        input: &ConferenceInput<'_>,
        selected: &str,
        groups: Vec<Vec<ScenarioId>>,
    ) -> CampaignResult<()> {
        let plan = self
            .plans(input)?
            .into_iter()
            .find(|p| p.segment == selected && p.affordable)
            .ok_or(CampaignError::InvalidProgression)?;
        let mut seen: BTreeSet<_> = self.history.iter().map(|r| r.scenario).collect();
        if input.played.contains(selected)
            || groups
                .iter()
                .any(|g| g.is_empty() || g.iter().any(|&id| !seen.insert(id)))
        {
            return Err(CampaignError::InvalidProgression);
        }
        self.spent = self
            .spent
            .checked_add(i64::from(plan.cost))
            .ok_or(CampaignError::InvalidProgression)?;
        self.conferences.push(ConferenceState {
            tag: input.tag.into(),
            approved: true,
            selected_plans: vec![FrontPlan {
                front_tag: input.front.into(),
                chosen_plan: Some(plan.segment),
            }],
        });
        self.recover_hqs();
        if !groups.is_empty() {
            self.phase = CampaignPhase::Ready(self.situations.len());
            self.situations.extend(
                groups
                    .into_iter()
                    .map(|g| g.into_iter().collect::<BTreeSet<_>>()),
            );
        }
        Ok(())
    }

    pub(super) fn recover_hqs(&mut self) {
        for levels in self.hq_levels.values_mut() {
            for (level, suppressed) in levels.values_mut() {
                *level += *suppressed;
                *suppressed = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_scenario::campaign_route::{Alternative, ReturningForces};
    #[test]
    fn token_cost_and_repeat_approval_are_transactional() -> CampaignResult<()> {
        let player = FactionId(1);
        let id = ScenarioId(1);
        let mut run = CampaignState::new(CampaignId(1), player, vec![vec![id]])?;
        run.start(id)?;
        run.commit_with_roster(
            &BattleOutcome {
                player,
                scenario: id,
                opponent: FactionId(2),
                winner: Some(player),
                objective_prestige: 10,
            },
            ReturningForces {
                tokens: ["pass".into()].into(),
                ..Default::default()
            },
        )?;
        let track = Track {
            default_segment: "base".into(),
            alternatives: vec![
                Alternative {
                    segment: "locked".into(),
                    cost: 0,
                    reward: 0,
                    tokens: vec![("other".into(), "pass".into())],
                },
                Alternative {
                    segment: "detour".into(),
                    cost: 50,
                    reward: 0,
                    tokens: vec![("first".into(), "pass".into())],
                },
            ],
        };
        let mut input = ConferenceInput {
            front: "f",
            tag: "c",
            track: &track,
            starting_prestige: 39,
            names: &BTreeMap::from([(id, "first".into())]),
            played: &BTreeSet::new(),
        };
        let plans = run.plans(&input)?;
        assert_eq!(plans.len(), 2);
        assert_eq!(plans[0].segment, "base");
        assert!(!plans[1].affordable);
        let before = run.clone();
        assert!(run.approve(&input, "detour", vec![]).is_err());
        assert_eq!(run, before);
        input.starting_prestige = 40;
        run.approve(&input, "detour", vec![])?;
        assert_eq!(run.balance(40)?, 0);
        let approved = run.clone();
        assert!(run.approve(&input, "detour", vec![]).is_err());
        assert_eq!(run, approved);
        let next = Track {
            default_segment: "base".into(),
            alternatives: vec![Alternative {
                segment: "free".into(),
                cost: 0,
                reward: 0,
                tokens: vec![("__segment".into(), "detour".into())],
            }],
        };
        let later = ConferenceInput {
            tag: "later",
            track: &next,
            played: &BTreeSet::from(["detour".into()]),
            ..input
        };
        run.approve(&later, "free", vec![vec![ScenarioId(2)]])?;
        assert_eq!(run.available().collect::<Vec<_>>(), vec![ScenarioId(2)]);
        assert_eq!(run.history().len(), 1);
        Ok(())
    }
}
