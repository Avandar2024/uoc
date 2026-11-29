//! Headless inspection of the structural slice.
//!
//! Only the explicitly synthetic fixture is supported. Legacy scenario import
//! (`main.yml`, `own/fow/playable.npz`, vector maps) is still unimplemented, so no
//! real scenario is accepted here.
use uoc_scenario::fixtures;
use uoc_simulation::SimulationSession;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.as_slice() != ["--fixture", "synthetic-duel"] {
        eprintln!("usage: uoc-sim-cli --fixture synthetic-duel");
        eprintln!("legacy scenario import remains unimplemented (see docs/RULE_QUESTIONS.md)");
        std::process::exit(2);
    }

    let scenario = fixtures::synthetic_duel();
    let session = match SimulationSession::from_scenario(&scenario) {
        Ok(session) => session,
        Err(error) => {
            eprintln!("scenario bootstrap failed: {error}");
            std::process::exit(1);
        }
    };

    println!(
        "fixture={} revision={} map_cells={} map_edges={} factions={:?}",
        scenario.map_name,
        session.revision(),
        scenario.map.len(),
        scenario.map.edges().len(),
        scenario.turn_sequence,
    );
    for faction in &scenario.turn_sequence {
        match session.observe(*faction) {
            Ok(view) => println!(
                "faction={faction:?} visible_hexes={} own_units={} enemy_contacts={} visible_hqs={} visible_objectives={}",
                view.visible_hexes().len(),
                view.own_units().len(),
                view.enemy_contacts().len(),
                view.visible_hqs().len(),
                view.visible_objectives().len(),
            ),
            Err(error) => {
                eprintln!("observation failed for {faction:?}: {error}");
                std::process::exit(1);
            }
        }
    }
    println!("rules=unimplemented (see docs/ACTION_CONTRACTS.md)");
}
