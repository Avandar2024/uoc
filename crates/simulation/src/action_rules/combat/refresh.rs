//! UNVERIFIED original sight policy. Change only cells entering or leaving
//! friendly sight. Preserve unrelated scenario fog and never mint missing masks.
use super::*;
use std::collections::BTreeSet;

pub(crate) fn sight(s: &GameState, map: &CombatMap, f: FactionId) -> ResultOf<BTreeSet<HexId>> {
    let mut seen = BTreeSet::new();
    let units = s
        .units
        .values()
        .filter(|u| u.faction == f && u.active_steps > 0)
        .filter_map(|u| u.at);
    let hqs = s
        .hqs
        .values()
        .filter(|h| h.faction == f)
        .filter_map(|h| h.at);
    for at in units.chain(hqs) {
        seen.insert(at);
        for (to, edge) in map
            .topology
            .neighbors(at)
            .ok_or(Error::InvalidPatch("observer outside combat topology"))?
        {
            if s.playable_hexes.contains(&to) && !map.blocked.contains(&edge) {
                seen.insert(to);
            }
        }
    }
    Ok(seen)
}

fn visibility(
    before: &GameState,
    after: &GameState,
    map: &CombatMap,
    p: &mut ProposedAction,
) -> ResultOf<()> {
    for (&faction, hidden) in &before.visibility.hidden_hexes {
        if before.action_history.iter().any(|r| {
            matches!(r.action(), GameAction::CardEspionage { .. })
                && matches!(r.actor(),ActionActor::Human(f)|ActionActor::Ai(f) if *f==faction)
        }) {
            continue;
        }
        let old = sight(before, map, faction)?;
        let new = sight(after, map, faction)?;
        let mut next = hidden.clone();
        next.extend(old.difference(&new).copied());
        for h in new.difference(&old) {
            next.remove(h);
        }
        if next == *hidden {
            continue;
        }
        for (entries, markers) in [
            (&before.visibility.intel_markers, true),
            (&before.visibility.intel_positions, false),
        ] {
            if let Some(prev) = entries.get(&faction) {
                let remaining = prev
                    .iter()
                    .copied()
                    .filter(|h| !hidden.contains(h) || next.contains(h))
                    .collect::<BTreeSet<_>>();
                if remaining != *prev {
                    let value = changed(prev, remaining);
                    p.delta.patches.push(if markers {
                        Patch::IntelMarkers { faction, value }
                    } else {
                        Patch::IntelPositions { faction, value }
                    });
                }
            }
        }
        p.delta.patches.push(Patch::HiddenHexes {
            faction,
            value: changed(hidden, next),
        });
        p.events.push(DomainEvent::VisibilityChanged { faction });
    }
    Ok(())
}

pub(super) fn prepare(
    s: &GameState,
    map: &CombatMap,
    mut proposal: ProposedAction,
) -> ResultOf<ProposedAction> {
    // A staged capture can change both sides' connectivity. Read all routes
    // from the same post-combat snapshot, before publishing any live patch.
    let mut after = s.clone();
    crate::transition::apply_delta(&mut after, &proposal.delta)?;
    visibility(s, &after, map, &mut proposal)?;
    if let Some(routes) = &after.hub_routes {
        for (phase, faction) in after.turn_sequence.iter().enumerate() {
            let mut hubs = after
                .supply_hubs
                .values()
                .filter(|h| h.faction == *faction)
                .peekable();
            if hubs.peek().is_none() {
                continue;
            }
            let sites = routes.sites_for_phase(&after, phase)?;
            for hub in hubs {
                let supplied = Some(sites.connected.contains(&hub.id));
                if hub.in_supply != supplied {
                    let mut next = hub.clone();
                    next.in_supply = supplied;
                    proposal.delta.patches.push(Patch::SupplyHub {
                        id: hub.id,
                        value: changed(hub, next),
                    });
                }
            }
        }
    }
    Ok(proposal)
}
