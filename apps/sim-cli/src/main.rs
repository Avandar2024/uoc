//! Local headless host for the synthetic fixture and original battle model.
mod battle;
use uoc_scenario::fixtures;
use uoc_simulation::SimulationSession;

#[global_allocator]
static GLOBAL_ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, database] = args.as_slice()
        && flag == "--saves"
    {
        if battle::saves::list(database).is_err() {
            eprintln!("Cannot read save catalog. Check database path and format.");
            std::process::exit(1);
        }
        return;
    }
    if let [mode, directory, operation, database, slot] = args.as_slice()
        && matches!(mode.as_str(), "--battle" | "--vs-ai")
        && matches!(operation.as_str(), "--new" | "--resume" | "--verify")
    {
        if battle::saves::saved(directory, mode == "--vs-ai", operation, database, slot).is_err() {
            eprintln!(
                "Saved battle stopped. Use a unique slot for --new and the original scenario, assets, binary and mode for --resume."
            );
            std::process::exit(1);
        }
        return;
    }
    if let [flag, directory, segments @ ..] = args.as_slice()
        && matches!(flag.as_str(), "--campaign" | "--campaign-vs-ai")
        && !segments.is_empty()
    {
        if battle::campaign(directory, segments, flag == "--campaign-vs-ai").is_err() {
            eprintln!("Campaign stopped. Check the selected segments and installed battle data.");
            std::process::exit(1);
        }
        return;
    }
    if let [flag, directory] = args.as_slice()
        && matches!(flag.as_str(), "--battle" | "--vs-ai")
    {
        if let Err(error) = battle::run(directory, flag == "--vs-ai") {
            eprintln!("Could not run the local battle ({error})");
            std::process::exit(1);
        }
        return;
    }
    if args.as_slice() != ["--fixture", "synthetic-duel"] {
        eprintln!("usage: uoc-sim-cli --fixture synthetic-duel");
        eprintln!(
            "       uoc-sim-cli --battle|--vs-ai <relative campaign scenario directory> [--new|--resume|--verify <database> <slot>]"
        );
        eprintln!("       uoc-sim-cli --saves <database>");
        eprintln!(
            "       uoc-sim-cli --campaign|--campaign-vs-ai <relative .usc directory> [--difficulty unmodified|classic|hard] [--new|--resume DATABASE] <front/segment> ... [@conference ...]"
        );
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
