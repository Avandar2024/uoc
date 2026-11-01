#!/usr/bin/env python3
"""Check that persistence cannot be used as a hidden authority shortcut."""
from pathlib import Path
import tomllib
root = Path(__file__).resolve().parents[1]
pkg = tomllib.loads((root/'crates/persistence/Cargo.toml').read_text())
deps = set(pkg['dependencies'])
assert {'rusqlite','ciborium','serde','zstd','blake3','uoc-simulation'} <= deps
assert 'bevy' not in deps and 'petgraph' not in deps
for name in ('rendering','interface','presentation','planning'):
    cfg=tomllib.loads((root/f'crates/{name}/Cargo.toml').read_text())
    assert 'uoc-persistence' not in cfg['dependencies'], name
sources = (root/'crates/persistence/src').glob('*.rs')
for path in sources:
    data=path.read_text()
    assert 'unsafe {' not in data, path
    assert 'unimplemented!()' not in data and 'todo!()' not in data, path
sql=(root/'crates/persistence/src/schema.sql').read_text()
assert all(x in sql for x in ['save_slots','action_journal','checkpoints','expected_revision'])
ck=(root/'crates/simulation/src/checkpoint.rs').read_text()
assert 'pub struct CommittedCheckpoint' in ck and 'revision: u64' in ck and 'pub revision:' not in ck
assert 'use uoc_simulation::GameState' not in (root/'crates/persistence/src/codec.rs').read_text()
print('persistence boundary, dependencies and fail-closed stubs: PASS')

rt=(root/'crates/runtime/src/save_bridge.rs').read_text()
assert 'TrustedSaveCoordinator' in rt and 'pub(crate) enum PublicSaveStatus' in rt
assert 'save-support' in (root/'crates/runtime/Cargo.toml').read_text()
