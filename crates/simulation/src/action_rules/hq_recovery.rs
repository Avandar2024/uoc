//! HQ.apply_supply, _get_supp_branches and branch_suppress/recover
//! (state/entities/decompiled_hq.py:234-263,294-306,368-387).
use crate::state::{HqBranchState, Orders};
use crate::{DeterministicRandomState, HqState, SimulationError as Error};
use std::collections::BTreeMap;
use uoc_domain::ActionKind;
use uoc_scenario::scenario_rasters::battle::HqBranch;
use uoc_spatial::HexMap;

type Branches = BTreeMap<HqBranch, HqBranchState>;

fn uniform(rng: &mut DeterministicRandomState, total: u32) -> Result<u32, Error> {
    if total == 0 {
        return Err(Error::InvalidPatch("empty HQ draw"));
    }
    let threshold = total.wrapping_neg() % total;
    loop {
        let [roll] = super::combat::rolls::<1>(rng, ActionKind::StartTurn)?;
        if roll >= threshold {
            return Ok(roll % total);
        }
    }
}

fn weight(name: HqBranch, branch: &HqBranchState, supplied: bool) -> u32 {
    match (supplied, name) {
        (false, HqBranch::Logistics) => 0,
        (false, _) => u32::from(branch.level),
        (true, _) if branch.level < branch.full => 3 - u32::from(branch.level),
        (true, _) => 0,
    }
}

// Game.random_choice, game.pyc byte offsets 118-194: half-open cumulative intervals.
fn select(branches: &Branches, supplied: bool, mut ticket: u32) -> Result<HqBranch, Error> {
    for (&name, branch) in branches {
        let size = weight(name, branch, supplied);
        if ticket < size {
            return Ok(name);
        }
        ticket -= size;
    }
    Err(Error::InvalidPatch("HQ draw outside cumulative weights"))
}

// Game._get_salt / random_randint (game.py:1721-1726). The source adds
// the HQ id and the two UV components, never a linear hex identifier.
fn outage_ticket(
    salt: &mut Option<u32>,
    rng: &mut DeterministicRandomState,
    hq: &HqState,
    map: &HexMap,
    total: u32,
) -> Result<u32, Error> {
    let uv = hq
        .at
        .and_then(|at| map.coord_of(at))
        .ok_or(Error::InvalidPatch("missing HQ coordinates"))?;
    let value = match *salt {
        Some(value) => value,
        None => {
            let value = uniform(rng, 999_999)? + 1;
            *salt = Some(value);
            value
        }
    };
    let sum = i64::from(value) + i64::from(hq.id.0) + i64::from(uv.u) + i64::from(uv.v);
    Ok(sum.rem_euclid(i64::from(total)) as u32)
}

pub(super) fn refresh(
    orders: &mut Orders,
    hq: &mut HqState,
    turn: u32,
    supplied: bool,
    rng: &mut DeterministicRandomState,
    map: &HexMap,
) -> Result<bool, Error> {
    // Supply zero on entry uses reorganization, without a suppression draw.
    if hq.at.is_none() || (supplied && turn <= 1) || (!supplied && hq.supply == 0) {
        return Ok(false);
    }
    let Some(branches) = orders.branches.get_mut(&hq.id) else {
        return Ok(false);
    };
    let inputs = orders
        .inputs
        .as_mut()
        .ok_or(Error::InvalidPatch("missing HQ inputs"))?;
    for b in branches.values() {
        if b.full > uoc_domain::MAX_HQ_BRANCH_LEVEL
            || b.level > b.full
            || b.actions.iter().any(|kind| {
                inputs.terms.get(&(hq.id, *kind)).map(|term| term.level) != Some(b.level)
            })
        {
            return Err(Error::InvalidPatch("inconsistent HQ branch"));
        }
    }
    let limited = hq.supply < uoc_domain::SupplyLevel::Full.get()
        || inputs.mobility.get(&hq.id).is_some_and(|m| m.moved);
    let total = branches
        .iter()
        .map(|(&name, b)| weight(name, b, supplied))
        .sum::<u32>();
    let selected = if total == 0 || (supplied && !limited) {
        None
    } else {
        let ticket = if supplied {
            uniform(rng, total)?
        } else {
            outage_ticket(&mut orders.hq_salt, rng, hq, map, total)?
        };
        Some(select(branches, supplied, ticket)?)
    };
    let mut changed = false;
    for (&name, b) in branches.iter_mut() {
        let next = if supplied && !limited {
            b.full
        } else if supplied && selected == Some(name) {
            b.level + 1
        } else if !supplied && (name == HqBranch::Logistics || selected == Some(name)) {
            b.level.saturating_sub(1)
        } else {
            continue;
        };
        if next == b.level {
            continue;
        }
        changed = true;
        b.level = next;
        for &kind in &b.actions {
            let term = std::sync::Arc::make_mut(inputs)
                .terms
                .get_mut(&(hq.id, kind))
                .ok_or(Error::InvalidPatch("missing HQ branch term"))?;
            term.level = next;
            if kind == ActionKind::MotorPool
                && let Some((current, _)) = &mut hq.motor_pool_branch
            {
                *current = next;
            }
        }
    }
    Ok(changed)
}
