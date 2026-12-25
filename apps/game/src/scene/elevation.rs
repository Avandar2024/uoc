use super::*;
#[test]
#[ignore = "requires the installed St. Vith scenario and LOD0 cache"]
fn installed_height_tiles_match_the_playable_board() {
    let battle = uoc_runtime::BattlePreview::load(std::path::Path::new(
        "_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith",
    ))
    .unwrap();
    let mut battle = split(battle).unwrap().1;
    let terrain = Relief::load(&mut battle).unwrap();
    assert_eq!(terrain.len(), battle.positions.len());
    assert!(
        battle
            .positions
            .iter()
            .any(|(id, _)| terrain.range(*id).unwrap() > 0.05)
    );
    for (id, at) in battle.positions {
        let mesh = terrain.mesh(id).unwrap();
        assert_eq!(mesh.count_vertices(), 331 + 60 * 4);
        assert_eq!(mesh.indices().unwrap().len(), (600 + 120) * 3);
        let hit = terrain
            .hit(
                id,
                at,
                Ray3d::new(at + Vec3::Y + Vec3::X * 0.01, Dir3::NEG_Y),
            )
            .unwrap();
        assert!((1.0 - 1e-5..1.3).contains(&hit));
    }
}
