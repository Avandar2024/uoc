#!/usr/bin/env python3
"""Static safeguards; run cargo check/test for actual type correctness."""
from pathlib import Path
root = Path(__file__).resolve().parents[1]
checks = {
 'crates/observation/src/update.rs': ['pub struct ObservationUpdate', 'pub struct OrderedObservation', 'pub fn update_to('],
 'crates/presentation/src/ports.rs': ['pub struct ActionRequest', 'pub struct ActionOutcome', 'pub enum CommandStatus'],
 'crates/presentation/src/frame.rs': ['pub struct VisibleFrame', 'pub fn accept(', 'pub fn clear(', 'pub fn epoch(', 'pub fn mask_generation('],
 'crates/presentation/src/projection.rs': ['struct ProjectionIndex', 'pub struct ProjectedObject', 'pub enum PresentationCue', 'fn synchronize(', 'pub struct ProjectionReset', 'set_if_neq('],
 'crates/runtime/src/lib.rs': ['struct Authority', 'fn commit_requests(', 'fn publish_observation(', 'SimulationSession'],
 'crates/interface/src/lib.rs': ['pub struct UiActionQueue', 'MessageWriter<ActionRequest>', 'pub struct UiFeedback'],
}
errors=[]
for path, tokens in checks.items():
 content=(root/path).read_text()
 errors += [f'{path}: missing {token}' for token in tokens if token not in content]
for crate in ('presentation','interface','rendering','planning'):
 folder=root/'crates'/crate
 if 'uoc-simulation' in (folder/'Cargo.toml').read_text(): errors.append(f'{crate}: authority dependency forbidden')
for path in ['crates/presentation/src/lib.rs','crates/presentation/src/ports.rs','crates/presentation/src/frame.rs','crates/presentation/src/projection.rs']:
 for line in (root/path).read_text().splitlines():
  if line.startswith('use uoc_simulation') or line.startswith('use uoc_runtime'):
   errors.append(f'{path}: forbidden import')
if errors: raise SystemExit('\n'.join(errors))
print('ECS / simulation bridge static contracts OK')
