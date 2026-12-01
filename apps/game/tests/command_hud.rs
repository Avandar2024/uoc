use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};
use uoc_domain::FactionId;
use uoc_interface::{CommandHudPlugin, InterfacePlugin};
use uoc_observation::{PlayerObservation, VisibleParts};
use uoc_presentation::{ActionRequest, PresentationPlugin, VisibleFrame};

#[test]
fn inspector_drops_concealed_contacts_and_supports_navigation() {
    use uoc_domain::{HexId, UnitId};
    use uoc_observation::EnemyContact;
    let mut app = App::new();
    app.add_plugins((PresentationPlugin, InterfacePlugin, CommandHudPlugin));
    app.init_resource::<ButtonInput<KeyCode>>();
    let snapshot = |revision, ids: &[u32]| {
        PlayerObservation::from_filtered_parts(
            FactionId(1),
            revision,
            VisibleParts {
                enemy_contacts: ids
                    .iter()
                    .map(|&id| EnemyContact {
                        id: UnitId(id),
                        last_seen_at: HexId(id),
                    })
                    .collect(),
                ..default()
            },
        )
    };
    app.world_mut()
        .resource_mut::<VisibleFrame>()
        .accept(snapshot(1, &[12, 10]))
        .unwrap();
    app.update();
    let mut texts = app.world_mut().query::<&Text>();
    let shows = |texts: &mut QueryState<&Text>, app: &App, needle: &str| {
        texts.iter(app.world()).any(|text| text.0.contains(needle))
    };
    assert!(shows(&mut texts, &app, "Enemy contact 10"));
    let marker = app
        .world_mut()
        .query::<(Entity, &uoc_presentation::VisibleHex)>()
        .iter(app.world())
        .find(|(_, hex)| hex.0 == HexId(12))
        .unwrap()
        .0;
    let click = |button| PointerClick {
        entity: marker,
        pointer: Pointer::new(
            bevy::picking::pointer::PointerId::Mouse,
            bevy::picking::pointer::Location {
                target: bevy::camera::NormalizedRenderTarget::None {
                    width: 1,
                    height: 1,
                },
                position: Vec2::ZERO,
            },
        ),
        button,
        hit: bevy::picking::backend::HitData::new(Entity::PLACEHOLDER, 1., None, None),
        duration: Default::default(),
        count: 1,
    };
    let mut focused = app
        .world_mut()
        .query_filtered::<&uoc_presentation::VisibleHex, With<uoc_presentation::InspectedObject>>();
    assert_eq!(focused.single(app.world()).unwrap().0, HexId(10));
    app.world_mut().trigger(click(PointerButton::Secondary));
    app.update();
    assert!(shows(&mut texts, &app, "Enemy contact 10"));
    app.world_mut().trigger(click(PointerButton::Primary));
    app.update();
    assert!(shows(&mut texts, &app, "Enemy contact 12"));
    assert_eq!(focused.single(app.world()).unwrap().0, HexId(12));
    assert!(app.world().resource::<Messages<ActionRequest>>().is_empty());
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyN);
    app.update();
    assert!(shows(&mut texts, &app, "Enemy contact 10"));
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.world_mut().trigger(click(PointerButton::Primary));
    app.update();
    assert!(shows(&mut texts, &app, "Last seen hex 12"));
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.world_mut()
        .resource_mut::<VisibleFrame>()
        .accept(snapshot(2, &[10]))
        .unwrap();
    app.update();
    assert!(!shows(&mut texts, &app, "Last seen hex 12"));
    assert_eq!(focused.single(app.world()).unwrap().0, HexId(10));
    assert!(shows(&mut texts, &app, "Enemy contact 10"));
    app.world_mut().resource_mut::<VisibleFrame>().clear();
    app.update();
    assert!(!shows(&mut texts, &app, "Enemy contact"));
    assert_eq!(focused.iter(app.world()).count(), 0);
}

#[test]
fn feedback_uses_public_messages_and_clears_on_viewer_handover() {
    use uoc_presentation::{ActionOutcome, CommandStatus, RequestId, UiRejectCode};
    let mut app = App::new();
    app.add_plugins((PresentationPlugin, InterfacePlugin, CommandHudPlugin));
    let view =
        |id| PlayerObservation::from_filtered_parts(FactionId(id), 7, VisibleParts::default());
    app.world_mut()
        .resource_mut::<VisibleFrame>()
        .accept(view(1))
        .unwrap();
    app.update();
    let rejection = ActionOutcome {
        id: RequestId(1),
        status: CommandStatus::Rejected {
            code: UiRejectCode::StaleRevision,
        },
    };
    app.world_mut().write_message(rejection.clone());
    app.update();
    let mut texts = app.world_mut().query::<&Text>();
    let prompt = "The view has changed. Review it before trying again.";
    assert!(texts.iter(app.world()).any(|text| text.0 == prompt));
    // Clear and republish before the HUD runs: it never observes an empty frame.
    app.world_mut().resource_mut::<VisibleFrame>().clear();
    app.world_mut()
        .resource_mut::<VisibleFrame>()
        .accept(view(2))
        .unwrap();
    app.world_mut().write_message(rejection);
    app.update();
    assert!(!texts.iter(app.world()).any(|text| text.0 == prompt));
    app.world_mut().write_message(ActionOutcome {
        id: RequestId(2),
        status: CommandStatus::Accepted {
            committed_revision: 8,
        },
    });
    app.update();
    assert!(
        texts
            .iter(app.world())
            .any(|text| text.0 == "Accepted at revision 8")
    );
    app.world_mut().resource_mut::<VisibleFrame>().clear();
    app.update();
    assert!(
        !texts
            .iter(app.world())
            .any(|text| text.0 == "Accepted at revision 8")
    );
}

#[test]
fn end_turn_is_available_only_with_a_published_view() {
    let mut app = App::new();
    app.add_plugins((PresentationPlugin, InterfacePlugin, CommandHudPlugin));
    app.update();
    let mut buttons = app
        .world_mut()
        .query_filtered::<(Entity, &Visibility), With<Button>>();
    let (entity, visibility) = buttons.single(app.world()).unwrap();
    assert_eq!(*visibility, Visibility::Hidden);
    app.world_mut().trigger(Activate { entity });
    app.update();
    assert!(app.world().resource::<Messages<ActionRequest>>().is_empty());
    app.world_mut()
        .resource_mut::<VisibleFrame>()
        .accept(PlayerObservation::from_filtered_parts(
            FactionId(1),
            7,
            VisibleParts::default(),
        ))
        .unwrap();
    app.update();
    assert_eq!(
        *buttons.single(app.world()).unwrap().1,
        Visibility::Inherited
    );
    app.world_mut().trigger(Activate { entity });
    app.update();
    assert_eq!(app.world().resource::<Messages<ActionRequest>>().len(), 1);
    app.world_mut()
        .resource_mut::<Messages<ActionRequest>>()
        .clear();
    app.init_resource::<uoc_interface::ReadOnlyHud>();
    app.update();
    assert_eq!(*buttons.single(app.world()).unwrap().1, Visibility::Hidden);
    app.world_mut().trigger(Activate { entity });
    app.update();
    assert!(app.world().resource::<Messages<ActionRequest>>().is_empty());
    app.world_mut().resource_mut::<VisibleFrame>().clear();
    app.update();
    assert_eq!(*buttons.single(app.world()).unwrap().1, Visibility::Hidden);
}
