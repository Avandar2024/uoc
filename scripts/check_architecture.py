#!/usr/bin/env python3
"""Fail CI if any crate crosses the hard capability boundaries by adding dependencies.

Rust types prevent access without a dependency. This manifest policy prevents an agent
from adding that dependency and silently bypassing the architecture.
"""
from pathlib import Path
import sys, tomllib
root=Path(__file__).resolve().parents[1]
allowed={
 'kernel':{'vstd'}, 'domain':{'kernel'}, 'observation':{'domain'}, 'numerics':{'parquet','ndarray','ndarray-npy','nalgebra','faer','differential-dataflow','timely'},
 'spatial':{'domain','kernel','numerics','rayon'}, 'scenario':{'domain','kernel','spatial','serde','serde_yaml_ng'},
 'logistics':{'domain','kernel','spatial','numerics'},
 'simulation':{'domain','observation','spatial','scenario','logistics'},
 'campaign':{'domain','scenario'},
 'planning':{'domain','observation','numerics'},
 'persistence':{'domain','simulation','scenario','campaign','serde','ciborium','zstd','blake3','rusqlite'},
 'presentation':{'domain','observation','bevy'},
 'runtime':{'domain','observation','simulation','presentation','persistence','planning','bevy'},
 'assets':{'numerics','serde','serde_yaml_ng','image','zip','npyz','basisu_c_sys'},
 'rendering':{'assets','domain','numerics','presentation','bevy'},
 'interface':{'domain','presentation','bevy'},
 'editor':{'domain','scenario','spatial','bevy'},
}
errors=[]
# Graph crate is explicitly prohibited by project decision; do not add it later.
for manifest in [root/'Cargo.toml', *root.glob('crates/*/Cargo.toml'), *root.glob('apps/*/Cargo.toml')]:
 if 'petgraph' in manifest.read_text(): errors.append(f'petgraph forbidden in {manifest}')
# Keep direct scientific-computing dependencies in a single adapter crate.
for manifest in root.glob('crates/*/Cargo.toml'):
 if manifest.parent.name != 'numerics':
  with manifest.open('rb') as f: deps=tomllib.load(f).get('dependencies', {})
  for d in ('ndarray', 'ndarray-npy', 'nalgebra', 'faer', 'differential-dataflow', 'timely'):
   if d in deps: errors.append(f'{manifest.parent.name} must use uoc-numerics instead of {d}')
for name,permitted in allowed.items():
 p=root/'crates'/name/'Cargo.toml'
 if not p.exists():errors.append(f'missing {p}');continue
 with p.open('rb') as f: pkg=tomllib.load(f)
 actual={x.removeprefix('uoc-') for x in pkg.get('dependencies',{})} - {'thiserror'}
 for dep in sorted(actual-permitted):errors.append(f'{name} MUST NOT depend on {dep}')
 if name not in {'presentation','runtime','rendering','interface','editor'} and 'bevy' in actual:
  errors.append(f'pure crate {name} depends on Bevy')
with (root/'Cargo.toml').open('rb') as f: workspace=tomllib.load(f)
with (root/'crates/kernel/Cargo.toml').open('rb') as f: kernel=tomllib.load(f)
if (set(kernel.get('dependencies', {})) != {'vstd'}
    or not kernel['dependencies']['vstd'].get('optional')
    or kernel.get('features') != {'verus': ['dep:vstd']}
    or kernel['package'].get('metadata', {}).get('verus', {}).get('verify') is not True):
 errors.append('kernel must verify its library and depend only on optional vstd')
for member in workspace['workspace']['members']:
 if not (root/member/'Cargo.toml').exists():errors.append(f'missing member {member}')
# Stop the formerly public authority / raw mutations from accidentally returning.
negative={
 'crates/presentation/src/lib.rs': ['uoc_simulation', 'SimulationSession', 'GameState', 'pub struct Authority'],
 'crates/planning/src/future.rs': ['uoc_simulation', 'GameState', 'UnitState'],
 'crates/planning/src/missions.rs': ['uoc_simulation', 'GameState'],
 'crates/simulation/src/session.rs': ['pub fn read(', 'pub fn new_unvalidated_fixture'],
}
for relative,banned in negative.items():
 content=(root/relative).read_text()
 for token in banned:
  if token in content and not content.startswith('//'):
   # These files include comments describing forbidden names; only check imports and declarations.
   if any(token in line for line in content.splitlines() if line.strip().startswith(('use ', 'pub fn read(', 'pub fn new_unvalidated_fixture', 'pub struct Authority'))):
    errors.append(f'forbidden API or import in {relative}: {token}')
# Explicit privacy gates: a generated change must NOT widen any capability surface.
privacy_requirements = {
 'crates/simulation/src/transition.rs': [
    'pub(crate) enum StatePatch', 'pub(crate) fn apply_delta(', 'pub(crate) fn undo_delta(',
    'pub(crate) patches: Vec<StatePatch>',
 ],
 'crates/simulation/src/rules.rs': [
    'struct Validated {', 'struct Prepared {', 'fn authorize(', 'fn prepare(', 'fn commit(',
 ],
 'crates/simulation/src/session.rs': [
    'pub struct PlayerSeat', 'session: &', 'pub struct IssuedCommand',
 ],
 'crates/runtime/src/lib.rs': ['struct Authority {', 'session: SimulationSession'],
 'crates/domain/src/actions.rs': ['pub struct ActionIntent {', 'expected_revision: u64', 'action: GameAction'],
}
for relative, required in privacy_requirements.items():
 content=(root/relative).read_text()
 for token in required:
  if token not in content:errors.append(f'privacy contract missing {token!r} in {relative}')
# Public declaration regressions, even if agent bypasses the manifest allowlist.
for relative,bad in {
 'crates/simulation/src/transition.rs': ['pub enum StatePatch', 'pub fn apply_delta(', 'pub fn undo_delta('],
 'crates/runtime/src/lib.rs': ['pub struct Authority'],
 'crates/domain/src/actions.rs': ['pub actor: ActionActor'],
}.items():
 content=(root/relative).read_text()
 for token in bad:
  if token in content:errors.append(f'forbidden public capability {token!r} in {relative}')
if errors:
 print('FAILED:');print('\n'.join(errors));sys.exit(1)
print('Capability dependency and API boundary checks passed')
