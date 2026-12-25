#!/usr/bin/env python3
"""Static sanity check; compilation and runtime tests must still run separately."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
errors=[]
render=r/'crates/rendering'
other_shaders = {'.wgsl', '.glsl', '.vert', '.frag', '.comp', '.hlsl', '.spv'}
for root in (r/'apps', r/'crates', r/'assets'):
    for path in root.rglob('*'):
        if path.suffix.lower() in other_shaders and path.is_file():
            errors.append(f'{path.relative_to(r)}: author project shaders in .wesl')
        if path.suffix == '.rs':
            source = path.read_text()
            for constructor in ('Shader::from_wgsl', 'Shader::from_glsl', 'Shader::from_spirv'):
                if constructor in source:
                    errors.append(f'{path.relative_to(r)}: use WESL instead of {constructor}')
for f in render.rglob('*.rs'):
    t=f.read_text()
    for term in ['use uoc_simulation', 'use uoc_runtime', 'use uoc_observation', 'GameState', 'StateDelta', 'SimulationSession']:
        if term in t and not all(term in line and line.lstrip().startswith('//') for line in t.splitlines() if term in line):
            errors.append(f'{f.relative_to(r)}: forbidden {term}')
for p, terms in {
    'crates/rendering/src/colorgrade/lut.wesl': ['texture_3d<f32>', 'textureSampleLevel', 'textureDimensions'],
    'crates/rendering/src/colorgrade/surface.wesl': ['@fragment', 'alpha_discard', 'colorgrade'],
    'crates/rendering/src/campaign/campaign.wesl': ['@fragment', 'texture_2d_array', 'project_map'],
    'crates/rendering/src/preview_board/ground.wesl': ['@fragment', 'apply_pbr_lighting', 'terrain_variation'],
    'crates/rendering/src/preview_board/sea.wesl': ['@fragment', 'apply_pbr_lighting', 'water_level'],
    'crates/rendering/src/preview_board/map_line.wesl': ['@fragment', 'apply_pbr_lighting'],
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
