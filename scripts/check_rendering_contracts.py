#!/usr/bin/env python3
"""Static sanity check; compilation and runtime tests must still run separately."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
errors=[]
render=r/'crates/rendering'
for f in render.rglob('*.rs'):
    t=f.read_text()
    for term in ['use uoc_simulation', 'use uoc_runtime', 'use uoc_observation', 'GameState', 'StateDelta', 'SimulationSession']:
        if term in t and not all(term in line and line.lstrip().startswith('//') for line in t.splitlines() if term in line):
            errors.append(f'{f.relative_to(r)}: forbidden {term}')
for p, terms in {
    'crates/rendering/src/lib.rs': ['RenderStage','BridgeStage::Animate','synchronize_poses'],
    'crates/rendering/src/layout.rs': ['RenderSpatialLayout','NonFinitePosition','DuplicateHex'],
    'crates/rendering/src/terrain.rs': ['ChunkExposure::NeedsMask','VisibleFrame'],
    'crates/rendering/src/visuals.rs': ['VisualAssetCatalog','Visibility::Hidden','Mesh3d'],
    'scripts/test_progress.py': ['heartbeat','terminate','--mode'],
    '.config/nextest.toml': ['slow-timeout','terminate-after','status-level'],
}.items():
    t=(r/p).read_text()
    for term in terms:
        if term not in t: errors.append(f'{p}: missing {term}')
if 'petgraph' in (r/'Cargo.toml').read_text():errors.append('petgraph forbidden')
if errors: raise SystemExit('\n'.join(errors))
print('Rendering contracts OK (static only; Rust compilation required)')
