//! Exercise both wrappers via an authenticated seat, including exact rollback.
use crate::test_support::{player_failure, player_step, undo_all, undo_step};
use crate::*;
use uoc_domain::*;

const ACTOR: FactionId = FactionId(1);
const UNIT: UnitId = UnitId(1);
const HQ: HqId = HqId(7);

fn battle(deployment: bool, prestige: i64) -> SimulationSession {
    let mut scenario = uoc_scenario::fixtures::synthetic_duel();
    scenario.deployment_enabled.insert(ACTOR, deployment);
    scenario.initial_units[0].hq = Some(HQ);
    scenario.initial_units[0].has_equipment = true;
    scenario.initial_hqs.push(uoc_scenario::InitialHq {
        id: HQ,
        faction: ACTOR,
        at: Some(HexId(1)),
        supply: 3,
        max_cp: 3,
        cp: 0,
        motor_pool_branch: None,
        motor_pool_flag: false,
    });
    let nation = NationalityCode("n".into());
    let parent = NationalityCode("p".into());
    let row = |item, nationality, price| StoreOffer {
        item,
        nationality,
        quantity: 1.try_into().unwrap(),
        price,
    };
    let store = vec![
        row(StoreItem::Equipment("infantry".into()), nation.clone(), 9),
        row(StoreItem::Step, nation.clone(), 2),
        row(StoreItem::Equipment("tank".into()), parent.clone(), 3),
        row(StoreItem::Equipment("tank".into()), parent.clone(), 5),
        row(StoreItem::Specialist("medic".into()), parent.clone(), 4),
    ];
    let mut elite = store.clone();
    for offer in &mut elite {
        offer.price *= 2;
    }
    let budget = BattleCardBudget {
        deck: Default::default(),
        prestige,
        player_assets: vec![],
        pending_rewards: None,
        conference_stores: Some(BattleConferenceStores::Active(
            [(
                "front".into(),
                ConferenceInventory {
                    store,
                    elite_store: Some(elite),
                },
            )]
            .into(),
        )),
    };
    SimulationSession::from_scenario_with_cards(&scenario, budget)
        .unwrap()
        .with_store_catalog(StoreCatalog {
            front: "front".into(),
            standard_xp_loss: 20,
            elite_xp_loss: 5,
            units: [(
                UNIT,
                StoreUnitTerms {
                    nationality: nation,
                    parent: Some(parent.clone()),
                    equipment: Some(("tank".into(), 2.try_into().unwrap())),
                    max_steps: 3.try_into().unwrap(),
                    max_specialists: 1,
                },
            )]
            .into(),
            specialists: [("medic".into(), (ACTOR, parent))].into(),
        })
        .unwrap()
        .with_emergency_hq_inputs(
            HQ,
            EmergencyHqInputs {
                area: [HexId(1)].into(),
                action: None,
            },
        )
        .unwrap()
        .with_supply_conditions(
            WeatherState::default(),
            [(
                UNIT,
                InitialSupplyCondition {
                    level: 3,
                    xp: 115,
                    ap: 3,
                    mp: 2,
                },
            )]
            .into(),
        )
        .unwrap()
}

fn buy(revision: u64, elite: bool, fp: &str) -> ActionIntent {
    let fp_identifier = ForcePoolIdentifier(fp.into());
    let action = if elite {
        GameAction::EliteStoreDeployUnit {
            unit_id: UNIT,
            fp_identifier,
        }
    } else {
        GameAction::StoreDeployUnit {
            unit_id: UNIT,
            fp_identifier,
        }
    };
    ActionIntent::new(revision, action)
}

/// Selected inventory first, then the inventory that must stay untouched.
fn stores(state: &GameState, use_elite: bool) -> (&[StoreOffer], &[StoreOffer]) {
    let cards = state.battle_resources.cards.as_ref().unwrap();
    let Some(BattleConferenceStores::Active(fronts)) = &cards.conference_stores else {
        panic!("missing conference inventory")
    };
    let front = &fronts["front"];
    let ordinary = front.store.as_slice();
    let elite = front.elite_store.as_deref().unwrap();
    if use_elite {
        (elite, ordinary)
    } else {
        (ordinary, elite)
    }
}

#[test]
fn store_steps_use_unit_equipment_and_selected_conference_only() {
    for (deployment, elite, price, xp) in [
        (true, false, 8, 100),
        (true, true, 16, 110),
        (false, true, 16, 110),
    ] {
        let mut session = battle(deployment, price);
        let (before, transition) =
            player_step(&mut session, ACTOR, buy(0, elite, "step__x__other"));
        assert_eq!(transition.events(), &[DomainEvent::PrestigeChanged]);
        let mut after = session.state_for_tests().clone();
        let unit = &after.units[&UNIT];
        assert_eq!(unit.experience, xp);
        assert_eq!(
            (unit.active_steps, unit.suppressed_steps),
            if deployment { (2, 0) } else { (1, 1) }
        );
        let cards = after.battle_resources.cards.as_ref().unwrap();
        assert_eq!(cards.prestige, 0);
        let (stock, other) = stores(&before, elite);
        let (remaining, untouched) = stores(&after, elite);
        assert_eq!(untouched, other);
        // One step and both tank rows are spent. Infantry and medic remain.
        assert_eq!(remaining, [stock[0].clone(), stock[4].clone()]);
        assert_eq!(remaining[0].price, if elite { 18 } else { 9 });
        undo_step(&mut after, &before, &transition);
    }
}

#[test]
fn store_specialists_rebuild_inactive_queue_and_undo() {
    for (deployment, elite) in [(true, false), (true, true), (false, true)] {
        let mut session = battle(deployment, 10);
        let (before, t) = player_step(&mut session, ACTOR, buy(0, elite, "spec__x__medic"));
        assert_eq!(t.events(), &[DomainEvent::PrestigeChanged]);
        let mut after = session.state_for_tests().clone();
        let (stock, other) = stores(&before, elite);
        let (remaining, untouched) = stores(&after, elite);
        assert_eq!(untouched, other);
        assert_eq!(remaining, &stock[..4]);
        let unit = &after.units[&UNIT];
        assert_eq!(unit.specialists[0].active, deployment);
        assert_eq!(unit.experience, 115);
        assert_eq!(
            after.battle_resources.cards.as_ref().unwrap().prestige,
            if elite { 2 } else { 6 }
        );
        assert_eq!(
            unit.recovery_queue.as_ref().unwrap().inactive,
            if deployment {
                vec![]
            } else {
                vec![RecoveryLoss::Specialist(0)]
            }
        );
        undo_step(&mut after, &before, &t);
    }
}

#[test]
fn failed_store_debits_never_consume_stock_or_prestige() {
    for elite in [false, true] {
        let mut session = battle(true, 1);
        assert_eq!(
            player_failure(&mut session, ACTOR, buy(0, elite, "step__x__n")),
            SimulationError::Rejected(RuleRejection::InsufficientResources)
        );
    }
    let mut session = battle(true, 100);
    let purchase = player_step(&mut session, ACTOR, buy(0, false, "eq__x__n__tank"));
    assert_eq!(
        player_failure(&mut session, ACTOR, buy(1, false, "step__x__n")),
        SimulationError::Rejected(RuleRejection::InsufficientResources)
    );
    undo_all(&mut session.state_for_tests().clone(), [purchase]);
}
