//! CLI entry point for *future* deterministic paired match benchmarking.
//! Budget inspection works today; actual matches require the trusted simulator.
use uoc_planning::strategy::Difficulty;
fn usage() {
    println!(
        "uoc-ai-benchmark --profiles | --run (unimplemented)\n\
             --profiles prints compile-time AI compute ceilings, NOT measured difficulty"
    );
}
#[global_allocator]
static GLOBAL_ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    let mut args = std::env::args().skip(1);
    let first = args.next();
    let extra = args.next();
    match (first.as_deref(), extra) {
        (Some("--help"), None) | (Some("-h"), None) | (None, None) => usage(),
        (Some("--profiles"), None) => {
            for (label, diff) in [
                ("normal", Difficulty::Normal),
                ("hard", Difficulty::Hard),
                ("expert", Difficulty::Expert),
            ] {
                let l = diff.limits();
                println!(
                    "{label}: max_nodes={} max_candidates={} max_bundle_size={} horizon_turns={} (advisory)",
                    l.max_nodes, l.max_candidates, l.max_bundle_size, l.horizon_turns
                );
            }
        }
        (Some("--run"), None) => {
            eprintln!(
                "benchmark not implemented: scenario fixtures, trusted runner and paired seed/seat swaps required"
            );
            std::process::exit(2);
        }
        _ => {
            usage();
            std::process::exit(2);
        }
    }
}
