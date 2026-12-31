//! Battle-local card actions against the explicitly attached campaign budget.
use super::propose_patches;
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::transition::{Change, StatePatch};
use crate::{BattleCardBudget, RuleRejection};
use crate::{GameState, SimulationError};
use uoc_domain::*;

fn budget(state: &GameState) -> Result<&BattleCardBudget, SimulationError> {
    if state.turn().phase_index != 0 {
        return Err(RuleRejection::InvalidPhase.into());
    }
    state.battle_resources().cards.as_ref().ok_or_else(|| {
        SimulationError::UnsupportedAction("battle has no attached campaign deck".into())
    })
}

fn propose_cards(
    state: &GameState,
    cards: BattleCardBudget,
    events: Vec<DomainEvent>,
) -> Result<ProposedAction, SimulationError> {
    propose_patches(
        state,
        vec![StatePatch::CardBudget(Change {
            before: budget(state)?.clone(),
            after: cards,
        })],
        events,
    )
}

pub(super) fn propose_resources(
    state: &GameState,
    after: crate::BattleResources,
    events: Vec<DomainEvent>,
) -> Result<ProposedAction, SimulationError> {
    propose_patches(
        state,
        vec![StatePatch::battle_resources(Change {
            before: state.battle_resources().clone(),
            after,
        })],
        events,
    )
}

/// `RecoupCard` (actions/card.py:13–36); campaign.recoup_card/undo_recoup.
pub(crate) fn action_recoup_card(
    state: &GameState,
    _command: &IssuedCommand,
    position: &CardPosition,
) -> Result<ProposedAction, SimulationError> {
    let cards = budget(state)?;
    let card = cards.deck.get(position).ok_or(RuleRejection::NoCard)?;
    let mut patches = Vec::new();
    let mut events = vec![DomainEvent::CardDeckChanged];
    if !card.used {
        let amount = if card.is_free { 0 } else { card.recoup };
        let after =
            cards
                .prestige
                .checked_add(amount)
                .ok_or(SimulationError::InvariantViolation {
                    reason: "prestige overflow",
                })?;
        patches.push(StatePatch::Prestige(Change {
            before: cards.prestige,
            after,
        }));
        events.push(DomainEvent::PrestigeChanged);
    }
    patches.push(StatePatch::RemoveCard {
        position: *position,
        card: card.clone(),
    });
    propose_patches(state, patches, events)
}

/// `Game.action_change_card_position(self, from_position, to_position)`, decompiled_game.py:1016.
/// `ChangeCardPosition` (actions/card.py:37–66). No capacity or range check.
pub(crate) fn action_change_card_position(
    state: &GameState,
    _command: &IssuedCommand,
    from_position: &CardPosition,
    to_position: &CardPosition,
) -> Result<ProposedAction, SimulationError> {
    let original = budget(state)?;
    let card = original
        .deck
        .get(from_position)
        .ok_or(RuleRejection::NoCard)?;
    if original.deck.contains_key(to_position) {
        return Err(RuleRejection::CardPositionOccupied.into());
    }
    propose_patches(
        state,
        vec![StatePatch::MoveCard {
            from: *from_position,
            to: *to_position,
            card: card.clone(),
        }],
        vec![DomainEvent::CardDeckChanged],
    )
}

/// `Game.action_add_pending_card(self, position, card_type, unit_id)`, decompiled_game.py:1019.
pub(crate) fn action_add_pending_card(
    state: &GameState,
    _command: &IssuedCommand,
    position: &CardPosition,
    card_type: &CardTypeTag,
    unit_id: &Option<UnitId>,
) -> Result<ProposedAction, SimulationError> {
    let mut cards = budget(state)?.clone();
    if cards.deck.contains_key(position) {
        return Err(RuleRejection::CardPositionOccupied.into());
    }
    let rewards = cards.pending_rewards.as_mut().ok_or_else(|| {
        SimulationError::UnsupportedAction("missing pending reward inputs".into())
    })?;
    let index = rewards
        .pending
        .iter()
        .position(|p| p.card.card_type == *card_type && p.card.unit == *unit_id)
        .ok_or(RuleRejection::NoPendingReward)?;
    let pending = rewards.pending.remove(index);
    // Campaign.add_card returns None for a full deck. The action still removes
    // the pending pair, without creating a unit or consuming prestige.
    if cards.deck.len() < rewards.deck_limit {
        let slot = if position.0 == 0 {
            // Sorted positive keys start with 1..=prefix. The next key is absent,
            // and prefix + 1 <= deck.len() + 1 <= deck_limit, so it fits usize.
            let prefix = cards
                .deck
                .range(CardPosition(1)..)
                .zip(1..=rewards.deck_limit)
                .take_while(|((key, _), expected)| key.0 == *expected)
                .count();
            CardPosition(prefix + 1)
        } else {
            *position
        };
        let mut card = pending.card;
        if let Some(id) = card.unit.filter(|u| u.0 != 0) {
            let ids = rewards
                .used_units_by_type
                .entry(card_type.0.clone())
                .or_default();
            if !ids.contains(&id) {
                ids.push(id);
            }
            if let std::collections::btree_map::Entry::Vacant(entry) = rewards.units.entry(id) {
                let mut unit = pending
                    .new_unit
                    .ok_or(SimulationError::InvariantViolation {
                        reason: "missing campaign reward unit document",
                    })?;
                unit.active_steps = match card.meta_type.split('_').next() {
                    Some("divisional") => 6,
                    Some("tactical") => 3,
                    _ => {
                        return Err(SimulationError::InvariantViolation {
                            reason: "unknown card unit strength type",
                        });
                    }
                };
                unit.xp = 300;
                entry.insert(unit);
            }
        }
        card.used = false;
        card.is_free = true;
        cards.deck.insert(slot, card);
    }
    propose_cards(state, cards, vec![DomainEvent::CardDeckChanged])
}

/// `Game.add_theater_asset_num` (game.py:1297–1319): finite stock and
/// per-turn capacity are distinct, and a total-use reward cannot increase unlimited stock.
fn apply_asset_reward(
    assets: &mut Vec<crate::TheaterAssetState>,
    reward: &crate::AssetCardReward,
    secondary: bool,
) -> Result<DomainEvent, SimulationError> {
    let (num, total) = match reward.increment() {
        Some(increment) => increment,
        None if secondary => {
            return Err(SimulationError::InvariantViolation {
                reason: "invalid secondary theater asset reward",
            });
        }
        None => return Err(RuleRejection::InvalidCardReward.into()),
    };
    let add = |counter: &mut u32, n| -> Result<(), SimulationError> {
        *counter = counter
            .checked_add(n)
            .ok_or(SimulationError::InvariantViolation {
                reason: "theater asset counter overflow",
            })?;
        Ok(())
    };
    if let Some(asset) = assets.iter_mut().find(|a| a.type_tag == reward.asset) {
        if total {
            if let Some(stock) = &mut asset.uses_total {
                add(stock, num)?;
                if let Some(waiting) = &mut asset.to_use_not_used {
                    let restored = (*waiting).min(num);
                    *waiting -= restored;
                    add(&mut asset.to_use, restored)?;
                }
            }
        } else {
            add(&mut asset.uses_turn, num)?;
            add(&mut asset.to_use, num)?;
            if let Some(stock) = &mut asset.uses_total {
                add(stock, num)?;
            }
        }
    } else {
        assets.push(crate::TheaterAssetState {
            type_tag: reward.asset.clone(),
            uses_total: total.then_some(num),
            uses_turn: if total { 1 } else { num },
            to_use: if total { 1 } else { num },
            to_use_not_used: total.then_some(0),
        });
    }
    Ok(DomainEvent::TheaterAssetReward {
        asset: reward.asset.clone(),
        number: num,
        total_uses: total,
    })
}

/// `PlayCard` (actions/card.py:119–156). Both rewards apply in order, even
/// when they name the same asset, but are committed as a single transition.
pub(crate) fn action_play_card(
    state: &GameState,
    _command: &IssuedCommand,
    position: &CardPosition,
) -> Result<ProposedAction, SimulationError> {
    let mut cards = budget(state)?.clone();
    let card = cards.deck.get_mut(position).ok_or(RuleRejection::NoCard)?;
    if card.used {
        return Err(RuleRejection::CardAlreadyUsed.into());
    }
    let primary = card
        .reward
        .as_ref()
        .ok_or(RuleRejection::InvalidCardReward)?;
    let mut events = vec![apply_asset_reward(
        &mut cards.player_assets,
        primary,
        false,
    )?];
    if let Some(second) = &card.secondary_reward {
        events.push(apply_asset_reward(&mut cards.player_assets, second, true)?);
    }
    if card.persistent {
        card.used = true;
    } else {
        cards.deck.remove(position);
    }
    events.push(DomainEvent::CardDeckChanged);
    propose_cards(state, cards, events)
}

/// `Game.action_card_truck(self, position, hq_id)`, decompiled_game.py:1025.
pub(crate) fn action_card_truck(
    state: &GameState,
    _command: &IssuedCommand,
    position: &CardPosition,
    hq_id: &HqId,
) -> Result<ProposedAction, SimulationError> {
    let cards = prepare_meta_card(state, position, "truck")?;
    let faction = state.turn().active_faction;
    if hq_id.0 == 0 {
        let before = state
            .battle_resources()
            .truck_queues
            .get(&faction)
            .ok_or_else(|| SimulationError::UnsupportedAction("missing truck queue".into()))?;
        let mut after = before.clone();
        after.add(0, 1)?;
        let mut proposal =
            propose_cards(state, cards, vec![DomainEvent::TrucksChanged { faction }])?;
        proposal.delta.patches.push(StatePatch::TruckQueue {
            faction,
            value: Change {
                before: before.clone(),
                after,
            },
        });
        return Ok(proposal);
    }
    let hq = state.hqs.get(hq_id).ok_or(RuleRejection::UnknownHq)?;
    if hq.faction != faction {
        return Err(RuleRejection::ForeignHq.into());
    }
    if hq.motor_pool_flag
        || hq.at.is_none()
        || !hq
            .motor_pool_branch
            .is_some_and(|(level, required)| level >= required)
    {
        return Err(RuleRejection::HqCannotMotorPool.into());
    }
    let mut p = propose_cards(state, cards, vec![DomainEvent::HqChanged { hq: *hq_id }])?;
    p.delta.patches.push(StatePatch::HqMotorPoolFlag {
        id: *hq_id,
        value: Change {
            before: false,
            after: true,
        },
    });
    // ap_none=0, ap_lock=2. The source tests membership, not the value of an existing pool assignment.
    for unit in state.units.values().filter(|u| {
        u.hq == Some(*hq_id)
            && !u.has_equipment
            && !matches!(u.action_points, 0 | 2)
            && u.motor_pool.is_none()
    }) {
        p.delta.patches.push(StatePatch::UnitMotorPool {
            id: unit.id,
            value: Change {
                before: None,
                after: Some(crate::state::MotorPoolState::Available),
            },
        });
        p.events
            .push(DomainEvent::UnitMotorPoolChanged { unit: unit.id });
    }
    Ok(p)
}

/// `Game.action_power_hq(self, position, hq_id)`, decompiled_game.py:1028.
/// `PowerHQ`: check the card before the target. At full supply `supp_max_cp` is zero.
pub(crate) fn action_power_hq(
    state: &GameState,
    _command: &IssuedCommand,
    position: &CardPosition,
    hq_id: &HqId,
) -> Result<ProposedAction, SimulationError> {
    let cards = prepare_meta_card(state, position, "power_hq")?;
    if hq_id.0 == 0 {
        return Err(RuleRejection::MissingHqTarget.into());
    }
    let hq = state.hqs.get(hq_id).ok_or(RuleRejection::UnknownHq)?;
    if hq.faction != state.turn().active_faction {
        return Err(RuleRejection::ForeignHq.into());
    }
    if hq.supply != uoc_domain::SupplyLevel::Full.get() || hq.command_points >= hq.max_cp {
        return Err(RuleRejection::HqCannotRefill.into());
    }
    let mut p = propose_cards(state, cards, vec![DomainEvent::HqChanged { hq: *hq_id }])?;
    p.delta.patches.push(StatePatch::HqCommandPoints {
        id: *hq_id,
        value: Change {
            before: hq.command_points,
            after: hq.max_cp,
        },
    });
    Ok(p)
}

/// `Game.action_card_elite_store(self, position)`, decompiled_game.py:1031.
/// Copy each participating conference's ordinary offers; never modify them in place.
pub(crate) fn action_card_elite_store(
    state: &GameState,
    _command: &IssuedCommand,
    position: &CardPosition,
) -> Result<ProposedAction, SimulationError> {
    let mut cards = prepare_meta_card(state, position, "store")?;
    let stores = cards.conference_stores.as_mut().ok_or_else(|| {
        SimulationError::UnsupportedAction("missing conference store inputs".into())
    })?;
    if let crate::BattleConferenceStores::Active(fronts) = stores {
        for inventory in fronts.values_mut() {
            let mut elite = inventory.store.clone();
            for offer in &mut elite {
                offer.price =
                    offer
                        .price
                        .checked_mul(2)
                        .ok_or(SimulationError::InvariantViolation {
                            reason: "elite store price overflow",
                        })?;
            }
            inventory.elite_store = Some(elite);
        }
    }
    let mut events = vec![DomainEvent::CardDeckChanged];
    events.extend(
        state
            .hqs
            .values()
            .filter(|hq| hq.faction == state.turn().active_faction && hq.at.is_some())
            .map(|hq| DomainEvent::HqChanged { hq: hq.id }),
    );
    propose_cards(state, cards, events)
}

/// `Game.action_card_espionage(self, position)`, decompiled_game.py:1034.
pub(crate) fn action_card_espionage(
    state: &GameState,
    _command: &IssuedCommand,
    position: &CardPosition,
) -> Result<ProposedAction, SimulationError> {
    let cards = prepare_meta_card(state, position, "espionage")?;
    let faction = state.turn().active_faction;
    let mut p = propose_cards(
        state,
        cards,
        vec![
            DomainEvent::CardDeckChanged,
            DomainEvent::VisibilityChanged { faction },
        ],
    )?;
    // Fill the active raster with false, even when it wasn't materialized before.
    p.delta.patches.push(StatePatch::HiddenHexes {
        faction,
        value: Change {
            before: state.visibility.hidden_hexes.get(&faction).cloned(),
            after: Some(Default::default()),
        },
    });
    if let Some(before) = state.visibility.intel_markers.get(&faction) {
        p.delta.patches.push(StatePatch::IntelMarkers {
            faction,
            value: Change {
                before: Some(before.clone()),
                after: Some(Default::default()),
            },
        });
    }
    if let Some(before) = state.visibility.intel_positions.get(&faction) {
        p.delta.patches.push(StatePatch::IntelPositions {
            faction,
            value: Change {
                before: Some(before.clone()),
                after: Some(Default::default()),
            },
        });
    }
    for unit in state
        .units
        .values()
        .filter(|u| u.faction != faction && u.has_defense_flag && u.hidden_defense)
    {
        p.delta.patches.push(StatePatch::HiddenDefense {
            id: unit.id,
            value: Change {
                before: true,
                after: false,
            },
        });
    }
    Ok(p)
}

fn prepare_meta_card(
    state: &GameState,
    position: &CardPosition,
    required: &str,
) -> Result<BattleCardBudget, SimulationError> {
    let original = budget(state)?;
    let card = original.deck.get(position).ok_or(RuleRejection::NoCard)?;
    if card.used {
        return Err(RuleRejection::CardAlreadyUsed.into());
    }
    if card.meta_type != required {
        return Err(RuleRejection::WrongCardMetaType.into());
    }
    let mut cards = original.clone();
    if card.persistent {
        cards
            .deck
            .get_mut(position)
            .ok_or(RuleRejection::NoCard)?
            .used = true;
    } else {
        cards.deck.remove(position);
    }
    Ok(cards)
}

/// `Game.action_card_arty_prep(self, position)`, decompiled_game.py:1037.
pub(crate) fn action_card_arty_prep(
    state: &GameState,
    _command: &IssuedCommand,
    position: &CardPosition,
) -> Result<ProposedAction, SimulationError> {
    let cards = prepare_meta_card(state, position, "arty_prep")?;
    let mut after = state.battle_resources().clone();
    after.cards = Some(cards);
    after.arty_prep = true;
    propose_resources(state, after, vec![DomainEvent::CardDeckChanged])
}

/// `Game.action_card_sabotage(self, position, uv=None, uvt=None)`, decompiled_game.py:1040.
pub(crate) fn action_card_sabotage(
    state: &GameState,
    command: &IssuedCommand,
    position: &CardPosition,
    uv: &Option<HexId>,
    uvt: &Option<LegacyUvt>,
) -> Result<ProposedAction, SimulationError> {
    let cards = prepare_meta_card(state, position, "sabotage")?;
    sabotage(state, command, *uv, uvt.as_ref(), Some(cards))
}

// Sabotage and PrecisionBombing share targets, but not payment. Apply the
// resource snapshot before any asset debit so overlapping patches undo in order.
pub(super) fn sabotage(
    s: &GameState,
    c: &IssuedCommand,
    uv: Option<HexId>,
    side: Option<&LegacyUvt>,
    cards: Option<BattleCardBudget>,
) -> Result<ProposedAction, SimulationError> {
    let missing = || SimulationError::MissingActionInputs(c.action().kind());
    let actor = s.turn().active_faction;
    let targets = super::orders::inputs(s, c)?
        .sabotage
        .get(&actor)
        .ok_or_else(missing)?;
    let mut after = s.battle_resources().clone();
    let mut events = vec![DomainEvent::SupplyInvalidated];
    if let Some(deck) = cards {
        after.cards = Some(deck);
        events.push(DomainEvent::CardDeckChanged);
    }
    let effect = if let Some(side) = side {
        let edge = super::orders::decode_edge(s, c, side)?;
        if !targets.bridges.contains(&edge) {
            return Err(RuleRejection::InvalidBridge.into());
        }
        super::orders::demolish(s, c, edge)?
    } else {
        let at = uv
            .filter(|at| targets.hubs.contains(at))
            .ok_or(RuleRejection::NoSupplyHub)?;
        let hub = super::logistics::unique_hub_at(s, at)?.ok_or(RuleRejection::NoSupplyHub)?;
        if s.turn_sequence().len() != 2 {
            return Err(missing());
        }
        let enemy_index = 1usize
            .checked_sub(s.turn().phase_index)
            .ok_or_else(missing)?;
        let enemy = s.turn_sequence()[enemy_index];
        if hub.faction != enemy
            || s.ownership().hex_owner.get(&at).ok_or_else(missing)? != &Some(enemy)
        {
            return Err(RuleRejection::NoSupplyHub.into());
        }
        if hub.trucks <= 0 {
            return Err(SimulationError::InvalidPatch("empty supply hub"));
        }
        let mut next = hub.clone();
        let lost = hub.trucks.min(2);
        next.trucks -= lost;
        after
            .truck_queues
            .get_mut(&enemy)
            .ok_or_else(missing)?
            .add(if enemy_index == 0 { 4 } else { 3 }, lost as u32)?;
        events.push(DomainEvent::TrucksChanged { faction: enemy });
        StatePatch::SupplyHub {
            id: hub.id,
            value: Change {
                before: Some(hub.clone()),
                after: (next.trucks > 0).then_some(next),
            },
        }
    };
    let mut patches = vec![effect];
    if &after != s.battle_resources() {
        patches.push(StatePatch::battle_resources(Change {
            before: s.battle_resources().clone(),
            after,
        }));
    }
    propose_patches(s, patches, events)
}

/// `Game.action_tactical_naval_landing(self, position, uv)`, decompiled_game.py:1043.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_tactical_naval_landing(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented(
        "action_tactical_naval_landing",
    ))
}

/// `Game.action_tactical_naval_assault(self, position, dfe_id)`, decompiled_game.py:1046.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_tactical_naval_assault(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented(
        "action_tactical_naval_assault",
    ))
}

/// `Game.action_tactical_naval_in_fow(self, position, uv)`, decompiled_game.py:1049.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_tactical_naval_in_fow(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented(
        "action_tactical_naval_in_fow",
    ))
}

/// `Game.action_tactical_para_drop(self, position, uv)`, decompiled_game.py:1052.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_tactical_para_drop(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_tactical_para_drop"))
}
