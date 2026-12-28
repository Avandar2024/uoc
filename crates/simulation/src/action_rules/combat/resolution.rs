//! Integer combat model. Only staged unit copies receive losses.
use super::{Error, ResultOf, UnitState, add};
use crate::RecoveryLoss;
use uoc_domain::{ActionKind, ActionKind::*};

pub(super) fn strength(u: &UnitState, cover: u8) -> i64 {
    let grade = u
        .experience
        .clamp(0, i32::from(uoc_domain::UnitExperience::MAX))
        / 100;
    let supply = u
        .supply_level
        .clamp(0, i32::from(uoc_domain::SupplyLevel::Full.get()));
    let entrenchment = u
        .entrenchment
        .clamp(0, i32::from(uoc_domain::MAX_ENTRENCHMENT));
    let specialists = u
        .specialists
        .iter()
        .filter(|x| x.active && !x.captured)
        .count() as i64;
    (i64::from(u.active_steps) * i64::from(6 + grade + supply) + specialists * 3)
        * (10 + i64::from(cover) + i64::from(entrenchment))
        / 10
}

/// (kills, suppression) by effective odds and quartile.
fn damage(power: i64, resistance: i64, roll: u32) -> (i32, i32) {
    const TABLE: [[(i32, i32); 4]; 4] = [
        [(0, 0), (0, 0), (0, 1), (1, 0)],
        [(0, 0), (0, 1), (0, 1), (1, 1)],
        [(0, 1), (0, 1), (1, 0), (1, 1)],
        [(0, 1), (1, 1), (1, 1), (2, 1)],
    ];
    let row = if power * 2 < resistance {
        0
    } else if power < resistance {
        1
    } else if power < 2 * resistance {
        2
    } else {
        3
    };
    TABLE[row][(roll >> 30) as usize]
}

/// Active specialists absorb hits in roster order, then ordinary steps.
/// Remove killed slots and remap both inactive and tow references.
fn hit(u: &mut UnitState, (kills, suppression): (i32, i32), roll: u32) -> ResultOf<i32> {
    let q = u
        .recovery_queue
        .as_mut()
        .ok_or(Error::InvalidPatch("missing combat queue"))?;
    if !q.matches(u.suppressed_steps as usize, &u.specialists) {
        return Err(Error::InvalidPatch("invalid combat queue"));
    }
    let mut strays = 0;
    for i in 0..kills + suppression {
        let lethal = i < kills;
        if let Some(slot) = u.specialists.iter().position(|x| x.active && !x.captured) {
            if lethal {
                u.specialists.remove(slot);
                for entry in &mut q.inactive {
                    if let RecoveryLoss::Specialist(j) = entry
                        && *j > slot
                    {
                        *j -= 1
                    }
                }
                q.tow_blocked = q
                    .tow_blocked
                    .iter()
                    .copied()
                    .filter(|j| *j != slot)
                    .map(|j| j - usize::from(j > slot))
                    .collect();
            } else {
                u.specialists[slot].active = false;
                q.inactive.push(RecoveryLoss::Specialist(slot));
            }
        } else if u.active_steps > 0 {
            u.active_steps -= 1;
            if lethal {
                u.losses = add(u.losses, 1)?;
                strays += ((roll >> i) & 1) as i32;
            } else {
                u.suppressed_steps = add(u.suppressed_steps, 1)?;
                q.inactive.push(RecoveryLoss::Step);
            }
        } else {
            break;
        }
    }
    if u.active_steps == 0 {
        u.action_points = 0;
        u.move_points = 0;
        if u.suppressed_steps == 0 {
            u.at = None;
        }
    }
    Ok(strays)
}

pub(super) fn attack_power(kind: ActionKind, unit: &UnitState) -> i64 {
    strength(unit, 0)
        * match kind {
            SetPieceAttack => 15,
            AssaultCrossing => 7,
            NavalAssault => 12,
            Pindown => 8,
            _ => 10,
        }
        / 10
}

pub(super) fn allows_assault(kind: ActionKind) -> bool {
    matches!(
        kind,
        Combat | SetPieceAttack | NavalAssault | AssaultCrossing
    )
}

fn impacts(kind: ActionKind, (k, sup): (i32, i32)) -> (i32, i32) {
    match kind {
        SuppressiveFire | FlyingArtillery => (0, k + sup + 1),
        Pindown => (0, k + sup),
        SaturationStrike => (k, sup + 1),
        _ => (k, sup),
    }
}

/// Staged unit and ordinary steps scattered by this side's losses.
pub(super) struct Losses {
    pub unit: UnitState,
    pub scattered: i32,
}

pub(super) struct Exchange {
    pub kind: ActionKind,
    pub power: i64,
    pub defense: i64,
    /// Strike, counterfire, defender stragglers, attacker stragglers.
    pub rolls: [u32; 4],
}

impl Exchange {
    pub(super) fn strike(&self, defender: &UnitState) -> ResultOf<Losses> {
        let mut unit = defender.clone();
        if self.kind == Pindown {
            unit.move_points = 0;
        }
        let [strike, _, defender_roll, _] = self.rolls;
        let damage = damage(self.power, self.defense, strike);
        let scattered = hit(&mut unit, impacts(self.kind, damage), defender_roll)?;
        Ok(Losses { unit, scattered })
    }

    pub(super) fn counterfire(&self, attacker: &UnitState) -> ResultOf<Losses> {
        let mut unit = attacker.clone();
        unit.action_points = 0;
        let scattered = if allows_assault(self.kind) {
            // Both sides fight at their pre-strike strength.
            let [_, counter, _, attacker_roll] = self.rolls;
            let damage = damage(self.defense, self.power, counter);
            hit(&mut unit, damage, attacker_roll)?
        } else {
            0
        };
        Ok(Losses { unit, scattered })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use uoc_domain::UnitId;

    #[test]
    fn odds_boundaries_select_the_higher_row() {
        for (power, expected) in [
            (4, [(0, 0), (0, 0), (0, 1), (1, 0)]),
            (5, [(0, 0), (0, 1), (0, 1), (1, 1)]),
            (10, [(0, 1), (0, 1), (1, 0), (1, 1)]),
            (20, [(0, 1), (1, 1), (1, 1), (2, 1)]),
        ] {
            for (column, hit) in expected.into_iter().enumerate() {
                let start = (column as u32) << 30;
                assert_eq!(damage(power, 10, start), hit);
                assert_eq!(damage(power, 10, start | 0x3fff_ffff), hit);
            }
        }
    }

    #[test]
    fn support_fire_converts_hits_before_applying_losses() {
        for kind in [SuppressiveFire, FlyingArtillery] {
            assert_eq!(impacts(kind, (2, 1)), (0, 4));
            assert_eq!(impacts(kind, (0, 0)), (0, 1));
        }
        assert_eq!(impacts(Pindown, (2, 1)), (0, 3));
        assert_eq!(impacts(SaturationStrike, (2, 1)), (2, 2));
        assert_eq!(impacts(Combat, (2, 1)), (2, 1));
    }

    #[test]
    fn counterfire_uses_its_own_draws_and_pre_strike_strength() {
        let mut unit =
            crate::bootstrap::state_from_scenario(&uoc_scenario::fixtures::synthetic_duel())
                .unwrap()
                .units
                .remove(&UnitId(1))
                .unwrap();
        unit.active_steps = 3;
        unit.suppressed_steps = 0;
        unit.specialists.clear();
        unit.recovery_queue = Some(crate::RecoveryQueue {
            inactive: vec![],
            tow_blocked: Default::default(),
        });
        let exchange = Exchange {
            kind: Combat,
            power: 10,
            defense: 20,
            rolls: [u32::MAX, 1 << 30, 0, 1],
        };
        let defender = exchange.strike(&unit).unwrap();
        let attacker = exchange.counterfire(&unit).unwrap();
        assert_eq!((defender.unit.active_steps, defender.scattered), (1, 0));
        assert_eq!((attacker.unit.active_steps, attacker.scattered), (1, 1));
        assert_eq!(attacker.unit.action_points, 0);
        assert_eq!(unit.active_steps, 3);
    }

    #[test]
    fn specialist_removal_remaps_inactive_and_tow_slots() {
        let mut u =
            crate::bootstrap::state_from_scenario(&uoc_scenario::fixtures::synthetic_duel())
                .unwrap()
                .units
                .remove(&UnitId(1))
                .unwrap();
        u.active_steps = 3;
        u.specialists = [true, false, true]
            .map(|active| crate::SpecialistState {
                active,
                captured: false,
                type_tag: "test".into(),
            })
            .into();
        u.recovery_queue = Some(crate::RecoveryQueue {
            inactive: vec![RecoveryLoss::Specialist(1)],
            tow_blocked: [1].into(),
        });
        assert_eq!(hit(&mut u, (1, 1), 0).unwrap(), 0);
        let q = u.recovery_queue.as_ref().unwrap();
        assert_eq!(q.tow_blocked, [0].into());
        assert_eq!(
            q.inactive,
            [RecoveryLoss::Specialist(0), RecoveryLoss::Specialist(1)]
        );
        assert!(q.matches(0, &u.specialists));
    }
}
