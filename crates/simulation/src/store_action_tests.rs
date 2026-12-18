//! Exercise both wrappers via an authenticated seat, including exact rollback.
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

fn buy(
    session: &mut SimulationSession,
    elite: bool,
    fp: &str,
) -> Result<Transition, SimulationError> {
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
    let intent = ActionIntent::new(session.revision(), action);
    session.player_seat(ACTOR).submit(intent)
}

#[test]
fn store_steps_use_unit_equipment_and_selected_conference_only() {
    for (deployment, elite, price, xp) in [
        (true, false, 8, 100),
        (true, true, 16, 110),
        (false, true, 16, 110),
    ] {
        let mut session = battle(deployment, price);
        let before = session.state_for_tests().clone();
        let transition = buy(&mut session, elite, "step__x__other").unwrap();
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
        let Some(BattleConferenceStores::Active(fronts)) = &cards.conference_stores else {
            panic!()
        };
        let front = &fronts["front"];
        let (spent, untouched) = if elite {
            (front.elite_store.as_ref().unwrap(), &front.store)
        } else {
            (&front.store, front.elite_store.as_ref().unwrap())
        };
        assert_eq!(untouched.len(), 5);
        assert_eq!(spent.len(), 2);
        assert_eq!(spent[0].price, if elite { 18 } else { 9 });
        crate::transition::undo_delta(&mut after, transition.delta()).unwrap();
        assert_eq!(after, before);
    }
}

#[test]
fn store_specialists_rebuild_inactive_queue_and_undo() {
    for (deployment, elite) in [(true, false), (true, true), (false, true)] {
        let mut session = battle(deployment, 10);
        let before = session.state_for_tests().clone();
        let t = buy(&mut session, elite, "spec__x__medic").unwrap();
        let mut after = session.state_for_tests().clone();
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
        crate::transition::undo_delta(&mut after, t.delta()).unwrap();
        assert_eq!(after, before);
    }
}

#[test]
fn failed_store_debits_never_consume_stock_or_prestige() {
    for elite in [false, true] {
        let mut session = battle(true, 1);
        let before = session.state_for_tests().clone();
        assert_eq!(
            buy(&mut session, elite, "step__x__n"),
            Err(RuleRejection::InsufficientResources.into())
        );
        assert_eq!(session.state_for_tests(), &before);
    }
    let mut session = battle(true, 100);
    buy(&mut session, false, "eq__x__n__tank").unwrap();
    let before = session.state_for_tests().clone();
    assert_eq!(
        buy(&mut session, false, "step__x__n"),
        Err(RuleRejection::InsufficientResources.into())
    );
    assert_eq!(session.state_for_tests(), &before);
}
