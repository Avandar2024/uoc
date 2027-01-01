# Rendering boundary — Bevy 0.20.1 / wgpu

## Scope and guiding principle

This renderer is **not** a second `GameState`. It consumes the sanitized `uoc-presentation::ProjectedObject`, `VisibleHex`, `ViewDetails`, `PresentationCue` and `VisibleFrame`. It MUST NOT import simulation, runtime or planning. It cannot infer a hex coordinate from `HexId`. The installed Ardennes LOD0 cache and its map registration are documented below. Other map families, LOD selection and full legacy shader parity remain **UNVERIFIED**.

## Shader sources

Use WESL for all project vertex, fragment and compute shaders. Keep custom
modules alongside their Rust renderer and register them with Bevy's
`embedded_asset!` and `embedded_path!`. Standard materials reuse Bevy
0.20.1's `mesh.wesl`, `pbr.wesl` and `pbr_prepass.wesl`. The weather, line and sea materials use forward
fragment stages in `preview_board/ground.wesl`, `preview_board/map_line.wesl`
and `preview_board/sea.wesl`.
The rendering contract checker covers project shader files and direct
Rust shader constructors in apps, crates and assets.

## Technology selection

| Area | Framework / format | Decision |
|---|---|---|
| Render pipeline | Bevy 0.20.1 3D + built-in wgpu backend | Retain Bevy's Extract/Prepare/Queue/Render pipeline; do not create a custom RenderGraph prematurely |
| 3D meshes | `Mesh3d`, `MeshMaterial3d<StandardMaterial>` | Typed modern API; shared handles rather than one material per unit |
| Terrain | CPU `HeightField` from `uoc-numerics` (`ndarray`), `TerrainMeshBuilder` interface | Indexed display grids with explicit spacing, UVs, normals and tangents; no per-hex entity requirement |
| Fog | `VisibleFrame` snapshot + fail-closed chunk visibility | Full chunk only if wholly visible; partial chunk **hidden** until a mask-aware GPU material is implemented |
| Unit rendering | existing `ProjectedObject` entities + `RenderPose` + optional `VisualAssetCatalog` | Presentation owns spawn/despawn; renderer only adds visuals |
| Diagnostics | `DiagnosticRenderingPlugin` | Explicitly opt-in shared primitives, a 3D camera and light |
| Animations | bounded `VisualCueQueue` from `PresentationCue` | Playback implementation deferred; never modify rules, do not guess timings |
| Map overlays | `OverlayRegistry` and typed `OverlayLayer` | Reject unseen hex IDs and clear stale revisions. Diagnostic outlines use approved centers |
| Advanced GPU features | **none yet** | No meshlets, compute culling, custom render graphs, asset pipelines or hand-rolled instancing before profiling |

Avoid `petgraph`, reintroducing `GameState`, and adding render-graph plugins without evidence.

## M9 terrain and decal decision for Bevy 0.20.1

Dry terrain uses shared materials with the optional color grade. Roads, railways and rivers use indexed strips on visible relief patches.
Their shared forward material extends StandardMaterial with the embedded
`crates/rendering/src/preview_board/map_line.wesl` fragment shader. Bindings
100 and 101 supply the strip and sampler. The shader feathers the strip edges
using screen-space derivatives and feeds the sampled color and coverage
to Bevy PBR lighting and post-processing. GPU appearance and performance remain UNVERIFIED.

### Installed color lookup tables

The battle adapter passes the scenario environment name to the renderer.
The base config/env.yml selects cg_terrain and cg_units. The local default
uses cg_neutral for terrain and cg_units_default for installed figures.
Terrain includes the ground, vegetation, buildings, water and linear decals.
Diagnostic flags, the HUD and campaign gallery retain their own colors.

The original colorgrade entry in config/textures.yml specifies uncompressed
RGB8, no sRGB conversion and no mip chain. The installed PNG strips place
red along columns, green along rows and blue in horizontal slices, inferred
from channel ramps. The upload uses RGBA8Unorm 3D textures with one level.
cg_neutral is 32 × 32 × 32. The other three installed tables are 64 × 64 × 32.
The WESL library colorgrade/lut.wesl samples at texel centers using hardware
linear filtering on all three axes. Each name is uploaded once and the
material extensions share bindings 110 and 111. Missing optional tables
leave the corresponding base appearance unchanged.

Hold F6 to preview cg_fow or F7 for cg_unplayable on projected terrain.
Releasing both restores the environment grade. These controls neither
request hidden cells nor change the playable area. No automatic tinted fog
surface is drawn because concealed geometry is removed from this view.

decompiled_renderer3d.py lines 302–305, 854–878 and 1001–1023 distinguish
terrain and unit lookup tables using stencil and framebuffer passes. Here
the forward materials convert bounded linear RGB to sRGB code values for
lookup after PBR processing, then return to linear RGB and restore the HDR
residual. Alpha is preserved. The lookup transfer function and visual parity
with the original fullscreen pass are UNVERIFIED.

### Snow and mud

For snow and mud, ground.wesl uses the installed weather diffuse as its
PBR base. The matching dry level-two texture supplies exposed soil at a
lower resolution. The extension binds that texture and sampler at 100–101,
a shared linear ground_noise image at 102 and its UV scale and weather
selector at 103. The noise uses tile.ground_noise_ws_size from constants.yml
with continuous map coordinates. See decompiled_view_tile.py NOISE_MAP_SCALE
and decompiled_renderer3d.py ground_noise. Exact tile offsets, noise channel
weights, slope response and roughness are UNVERIFIED preview choices.

The fragment stage varies cover on the current cell only. It does not
sample adjacent terrain or move vertices. The dry underlay adds about
5.33 MiB per eligible index at 1024 square with mips. The shared 3000 by
2580 noise image adds about 29.53 MiB as RGBA8. Missing optional data
keeps the original diffuse material. Ground normal maps remain disabled.

### Sea and river surfaces

The board uploads the two water_n images once as linear repeating textures.
Each layer uses its own constants.yml water velocity and scale. The sea
extension binds the images at 100 and 102, the sampler at 101, flow vectors
at 103 and 104 and the normalized water level at 105. The sea material is
shared by visible sea meshes, including on maps without river lines. Missing
water inputs retain the diagnostic sea palette. Missing normals also leave
river decals static.

The fragment shader compares the current fragment's elevation with
tile.water_height divided by row pitch. Normal perturbation, shallow water
tint, foam and grazing-angle color are visual approximations (UNVERIFIED).
No neighboring cell or scene depth is sampled. The relief mesh, dark cut
sides, selection anchors and picking geometry are unchanged. Screen-space
derivatives attenuate distant waves. River strips also damp ripples and
raise roughness near their painted banks.

### Evidence from the local installation

The launcher selects Sonnenwende. Its main.yml specifies europe_10 and snow.
The inclusive bounds of playable_area are u=211..240 and v=147..168.
All 660 entries in that **bounding rectangle** of game_data/ground.npz
have index 0 (clear). This is not a playable-cell count. Ardennes also has
only index 0. For a blending fixture, select an actual boundary in normandy_2
(indices 0 and 3) and verify that both sides are in the observer's mask.

The 12 level-zero ground_d KTX2 files are 4096 square, ETC1S, sRGB, with
13 mip levels. At the current RGBA8 upload format, each full chain costs
89,478,484 bytes, about 85.33 MiB. All 12 would total about 1 GiB before
staging, CPU copies or normals. These numbers are computed from dimensions,
not measured GPU residency. Only consider layers used by the selected
map area and initial weather. Files ending in _01 through _05 are legacy
mip levels, not additional material layers.

All 12 ground_ns level-zero headers report ETC1S and sRGB. The base
model_ns set reports UASTC and linear encoding. The filename rule in
convert_dds.sh matches model_ns and names ending in _ns.dds but misses
ground_ns/*_ns_00.dds. Verify source channel values and the conversion
before enabling ground normals. Changing the GPU view alone cannot prove
that the source samples survived conversion.

### Choice by rendering job

| Job | Proposed Bevy path | Constraints |
|---|---|---|
| Dry terrain | Shared base material with optional 3D LUT | No secondary soil texture |
| Static road, rail and river markings | Indexed ribbon meshes using the diffuse atlas and StandardMaterial | Clip to visible relief triangles, interpolate elevation, carry cumulative distance across cuts and exclude from picking. Reuse atlas handles. |
| Mixed ground after profiling | ExtendedMaterial with StandardMaterial as base and a 2D array binding | Validate equal extents, mip count and format. Set the layer and mip data order explicitly. Use separate layer indices and weights and blend before lighting. |
| Small local marks | Optional ForwardDecal | Requires DepthPrepass. The diagnostic camera's SSAO already requires it. Screen-depth projection can hit units or extend beyond the allowed cell. Use only after receiver and visibility isolation are demonstrated. |
| ClusteredDecal | Defer | Requires bindless textures and compatible hardware. Box projection can affect unrelated surfaces. |

The 0.20.1 source references are bevy/examples/shader/extended_material.rs,
array_texture.rs, bevy_pbr/src/decal/{forward,clustered}.rs and
bevy_pbr/src/ssao/mod.rs. The extension example reserves bindings from
100 and uses WESL. The array example uses a 2d_array binding and MeshTag.
A tag selects a single layer. It cannot supply a spatial blend by itself.
A texture array is independent of the bindless feature used by clustered
decals. Keep the existing render graph.

### Prototype acceptance

1. Gather a baseline for visible cells, loaded materials, draw calls,
   texture bytes, frame time and camera movement with the same camera path.
2. Use one road crossing a slope and a visibility boundary. Attach the
   clipped geometry to the visible parent, with no shadow casting or picking.
   Validate disappearance on concealment, observer reset and observation
   failure. No partial chunk may be shown without a validated fog mask.
3. Compare the same scene with and without strips. Check joins, depth
   fighting, atlas bleed and selection. Keep material handles shared.
4. Only evaluate a mixed-ground shader on a verified multi-index scene.
   Check palette fallback, array length and device limits. If chunk masking
   is later introduced, test depth, shadow and prepass visibility too.

## Ordered ECS integration

`BridgeStage::Project` (already deferred and completed) →
`BridgeStage::Animate` / `RenderStage::AttachPose` → `BindMesh` → `Position` → `Visibility` → `Overlays` → `CollectCues`.

- `ProjectedObject` has *ephemeral* Bevy entity IDs. Domain IDs are never replaced by ECS `Entity`.
- `RenderSpatialLayout` is an explicitly supplied static map of `HexId → Vec3`. Accept only trusted, approved display coordinates. Unknown entries result in `RenderPose::Unresolved` and `Visibility::Hidden`.
- `VisualAssetCatalog` contains shared Bevy asset handles. RenderingPlugin works without assets so headless tests need neither a window nor GPU.
- DiagnosticRenderingPlugin is not production artwork; it requires `DefaultPlugins` with input and asset resources. Arrow keys pan the fixed-angle camera, the wheel zooms around its focus, F centers it on the currently outlined marker without changing zoom, and Home refits the visible cells. F is a one-time recenter, not a tracking mode. These are diagnostic controls, not a reproduction of the legacy camera. A white ring outlines the HUD's inspected object only when the projected marker is bound, visible, and has a resolved render pose. The outline is drawn each frame rather than caching its previous position.
- `TerrainChunkManifest` labels which visible hex IDs belong to each render chunk; partial chunks must be masked by a future material, never shown unconditionally.
- Animation cues describe only the difference between two authorized observations. An animation system cannot infer unseen intermediary locations.

## Explicitly unimplemented

1. Exact legacy camera projection and validation across map families.
2. Rebuilding missing caches, chunk seam smoothing, tileset atlas, height-layer blending, vegetation beyond Ardennes winter and chunk paging.
3. Material catalog loading from licensed assets, model pivots, silhouette and unit marker layout.
4. GPU fog masking of partially visible chunks; currently hidden (safe but incomplete).
5. Production camera controls, motion interpolation and production overlay geometry. Picking visible object meshes already works in the diagnostic view.
6. GPU performance tuning; first establish budgets and reproducible profiles on representative maps.

These are visible TODO contracts; current debug visuals are not a working game.

## Acceptance checks

- New rendering code has no direct `uoc-simulation`, `uoc-runtime`, or `GameState` references.
- Adding or moving a visible unit changes `RenderPose` in a headless ECS test. Unknown map geometry never displays stale visual data.
- Clearing visibility despawns projected entities and drops stale overlays.
- Every render handle is shared by asset kind rather than allocating per entity.
- No action decisions are made in a render System.
- Run `python3 -u scripts/test_progress.py --mode quick --heartbeat 10`, then `--mode full` in CI.

## M4 local battle preview

```sh
./scripts/dev cargo run -p uoc-game --locked -- --battle _packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith
```

Click a friendly model, right-click a visible cell to query a route, then press
Enter to move. Escape cancels the preview. The board uses an original
flat-topped hex grid centered on the static playable map. Visible cells share
a common topology, unique cached relief meshes and a palette of ten textured materials with a neutral fallback. The UV
offset follows `decompiled/tools/map/decompiled_hexmap.py:345–361` with
row pitch normalized to one display unit. The display radius of 0.573
leaves gaps that reject clicks. The rule importer still sets elevation to
zero (`crates/scenario/src/scenario_rasters/battle.rs`). The board removes concealed cells when
the fog mask changes. Unit and objective markers use shared Bevy materials,
and Gizmos draw the currently authorized route. Exact legacy camera parity remains UNVERIFIED.

The runtime loads the installed scenario and binds the first faction.
The battle board is a movement preview for that seat, so the HUD hides
the phase-ending button in this mode.
Route requests carry the current frame epoch and revision. Runtime validates
the selected unit and destination against that frame, calls the authoritative
route query, and publishes only paths contained in the same visible frame.
The application confirms through the standard Move request. Committing a
move republishes observation before projection and invalidates the old route.

The installed-data test `installed_st_vith_route_commit_updates_the_bevy_board`
in the game's `visibility_bridge` integration target exercises the same
runtime, route messages, Move commit, fog publication and marker projection.

```sh
./scripts/dev cargo test -p uoc-game --locked --test visibility_bridge installed_st_vith_route_commit_updates_the_bevy_board -- --ignored
```

## Legacy shader coverage

The 25 descriptors in the local `_packages/base/shaders` directory define
the inventory below. Their bindings give evidence for pass inputs. The
diagnostic scene uses Bevy pipelines and project-owned materials. Visual
parity and original parameter values are UNVERIFIED.

| Local descriptor | Bevy implementation and remaining work |
|---|---|
| `fxaa` | Native camera FXAA. |
| `ssao` | Native camera SSAO with depth and normal prepasses. |
| `object_shadow` | Directional shadow maps for available projected meshes. |
| `tile_shadow` | Diagnostic board cells use the same shadow pipeline. Sampled terrain patches receive and cast shadows. |
| `trees_shadow` | Installed winter tree meshes cast alpha-masked shadows. |
| `object` | Shared PBR markers and local winter buildings with diffuse textures. Normal and specular textures remain pending. |
| `tile` | Lit diagnostic board. Terrain texture blending requires decoded layer weights and UVs. |
| `build_tile_heightmap` | Requires a validated mapping from feature textures and scale parameters to height samples. |
| `build_tile_normalmap` | Diagnostic terrain uses area-weighted mesh normals. Baking a normal texture is deferred. |
| `trees` | Ardennes winter reads tree CSV instances, model geometry and the local cutout atlas. |
| `water` | Sea and river materials share two animated normal maps. Refraction remains deferred. |
| `render_fow_map` | The board uses a CPU visibility mask from `VisibleFrame`. A GPU mask is still needed for partial terrain chunks. |
| `fog_of_war` | The board removes concealed cells and markers. Soft screen-space compositing requires a validated GPU mask. |
| `unplayable_area` | Board geometry is limited to the approved playable layout. Edge shading still requires boundary geometry. |
| `line` | Route Gizmos use an authorized visible path. Depth-dependent stipple is pending. |
| `unit_selection` | Diagnostic wireframe highlights the visible inspected marker. |
| `unit_selection_stencil` | Requires a mask for marker silhouettes and a compositing pass. |
| `partial_transform_strip` | Requires a defined strip mesh and verified transform inputs. |
| `particle_effect` | Requires effect presets, texture bindings and sanitized event triggers. |
| `blit` | Bevy presents the camera output. Legacy LUT and depth-linearization variants remain separate work. |
| `gauss_blur` | Requires a defined target image and separable post-process. |
| `colorblind_correction` | Requires a camera color transform and a user-facing correction setting. |
| `ui` | Bevy UI draws the command HUD. |
| `billboard` | Requires a camera-facing world marker with a defined sprite or text binding. |
| `campaign` | Requires a campaign map view and its layered map inputs. |

## Explicit display grids

`GridTerrainMeshBuilder::build` accepts approved display heights and positive
X/Z spacing. Rows advance along +Z and columns along +X from a local origin.
The caller supplies the chunk transform, shared material, complete manifest
coverage and `TerrainChunkView`. Keep visibility hidden until synchronization.
UVs cover one chunk. Normals use area-weighted triangle contributions within
the chunk. The battle preview uses a separate hex lattice to clip the surface to visible cells.

`decompiled/uoc2/common/decompiled_heightmap.py:16–28,86–108` provides
evidence for cross products and tiled height samples. Legacy correspondence
of the display axes, triangulation and UVs remains **UNVERIFIED**.
Diagnostic overlays use nested outlines on the unit-scale preview board.
The movement preview outlines only a fully resolved, authorized path.

## Diagnostic surface palette and cache evidence

The preview resolves playable terrain raster codes through the selected
`config/terrain/terrain.yml` symbols and explicit sea classification.
Original 64 × 64 patterns distinguish open land, bocage, forest, desert,
tundra, marsh, hills, mountains, cities and sea. Alpine shares mountains,
salt marsh shares marsh and dunes share desert. These are display choices.
Unmapped cells stay neutral. Only visible cells receive mesh instances. Ardennes snow scenes use the local winter adapter below instead of the diagnostic palette.

St. Vith selects `ardennes` in its main.yml. The installed map's
`__cache/map_heightmap` contains feature inputs. In contrast, sampled
`__cache/tiles/0000_0000.npz` and `0000_0001.npz` contain
`heightmap_lod_0.npy` with shape (256, 256, 4), little-endian u16.
`decompiled/uoc2/common/decompiled_cache.py::load_tile_heightmap` reads
channel 3 with reversed rows. `decompiled_heightmap.py:147–167` then
crops, reverses, transposes and scales by TILE.height / 65535.
The two row reversals cancel. For Ardennes, `config/constants.yml:24–33`
and `data/maps/ardennes/map.yml` give 12 map units per tile, 241 samples
starting at pixel 7, height scale 2/65535 and hex radius 1. Map Y becomes
display Z. Divide all three axes by the row pitch (radius × √3).
A local comparison of 21,690 pairs per axis on the 100 installed tiles
found identical X seams and six Y differences of at most two u16 levels.

The preview bilinearly samples each playable cell at 331 vertices and
builds 600 top triangles plus 120 side triangles. Each distinct patch is
uploaded on first visibility and its handle survives concealment. The
board removes concealed mesh instances. Ray picking tests the same top
triangles, excluding the sides. Each figure samples terrain at its formation offset. A known pose outside the current mask stays undrawn.
Interpolation, narrow gaps, side walls, flag profile and camera framing
are diagnostic choices. Exact legacy visual parity remains UNVERIFIED.
Only trusted installed NPZ files are supported. Missing tiles, including
uncached sea tiles on other maps, fail loading explicitly. Full-map CPU
sampling and mesh retention have not been profiled on large scenarios.

## GPU acceptance on St. Vith

Run from a graphical host. Omit UOC_CAPTURE_DIR for interactive play.
The capture mode uses synchronous pipeline compilation, saves three local
window frames, then exits. The two close views target the highest visible
unit anchor and the visible cell with the greatest elevation range.

```sh
./scripts/dev cargo build --locked -p uoc-game
./scripts/dev env UOC_CAPTURE_DIR=generated-game-assets/st-vith-models WGPU_BACKEND=vulkan WGPU_ADAPTER_NAME=NVIDIA timeout 100 target/debug/uoc-game --battle _packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith
./scripts/dev cargo test -p uoc-game --locked installed_ -- --ignored
```

The RTX 3060 Laptop GPU Vulkan run produced overview.png, relief.png and
slope.png at 2270 × 1358. Revision 0 showed 56 visible cells of 209
playable patches. The images cover framing, relief, shadows, selection
and fog boundaries. Movement and surface picking have separate Rust tests.
These still frames provide no frame-time or interactive input measurements.

## Installed winter scenery

The preview selects this adapter for snow on ardennes and english_channel.
St. Vith uses snow and WAL uses pure_snow. The two maps reference the same
supported winter tree variants and building meshes. WAL visual alignment
remains UNVERIFIED.
All textures and geometry are read from the user's trusted installation
at runtime. No asset pack or extracted meshes are written by the adapter.
Generated screenshots remain local. Redistribution rights are UNVERIFIED.

- Static ground is independent of winter scenery. The preview reads the
  map-sized uint8 ground array from game_data/ground.npz at approved (u,v)
  coordinates. The index selects terrain.ground_types in config/constants.yml.
  The initial weather selects a diffuse map under assets/textures/ground_d.
  A weather-independent name is also supported. The suffix 00 denotes level
  zero. KTX2 files carry their own mip chain. Each used index shares a material.
  Missing archives or maps retain the diagnostic palette. Invalid arrays fail.
  Water uses the sea material when available. Unmapped cells keep their existing presentation.
- Evidence comes from tools/map/decompiled_vector_map_base.py get_ground(),
  uoc2/common/decompiled_world_view.py lines 38–59, tools/map/processing/
  decompiled_ground_raster.py lines 64–80 and tools/prep/decompiled_ground.py
  lines 22–58. Ardennes contains only ground index 0 (clear), and St. Vith
  supplies snow. Map-space UVs repeat at tile_size / ground_color_map_scale.
  Exact orientation, blending and per-cell weather remain UNVERIFIED.
  The preview binds shared ground materials directly. It does not blend edges.
- Road, rail and river artwork comes from lines/*.yml and the matching NPY
  coordinates. The map's assets.yml orders layers. Line parts can override
  the subtype or feature. The lookup follows tools/map/decompiled_map_line.py
  lines 143–169 and decompiled_line_parts.py lines 15–25. The strip size
  comes from assets/meta/map/<layer>/<feature>.yml, as in
  processing/decompiled_decal_tiles.py lines 21–28. Each referenced strip
  is cropped from the level-zero decals_d atlas using its bin layout.
  The preview selects rivers, roads and rail. Layer order comes from
  assets.yml with a stable road-before-rail tie break. Material depth bias
  follows this order. Major and minor rivers share two repeating water_n
  normal maps when both files and constants.yml water settings exist. Missing
  inputs leave the static decal intact. Wadi and ridge strips stay static.
  World XZ scrolling, equal normal weighting and roughness are preview choices
  (UNVERIFIED). Channel excavation remains deferred. The importer skips rotated entries.
  Each style shares a repeating texture cropped from the atlas. The renderer
  clips relief top faces against the strip sides and bisector planes, interpolating
  heights and using cumulative map distance for U. Each cell caches the resulting
  mesh per style on first visibility. Child entities follow parent concealment
  and ignore picking and shadow casting. The two-half-width miter limit, straight
  segments and depth bias are preview choices. Sharp turns, bridge spans and
  transitions across the diagnostic bevel gaps remain UNVERIFIED.
- The two tree models use the snow quadrants documented in
  assets/atlases/trees_d/0001_0512.yml. The UV transform follows
  decompiled/engine/gl/decompiled_model_manager.py lines 84–91.
  CSV positions and YML building transforms come from the map's features.
- City and house metadata reference city_ATLAS_d.ktx2. The single-material
  model reader supports the packed and float normal layouts observed in
  the installation and described in decompiled/tools/decompiled_model_tools.py
  lines 43–51 and 70–84. Orientation and lighting parity remain UNVERIFIED.
- Features belong to the cell containing their anchor. They despawn with
  that cell. Silhouettes can extend past a cell edge. Foliage can occlude figures.
  Enemy contacts have no authorized type and keep generic markers.
- The local St. Vith test found 9,900 static placements across playable
  cells and ten shared model meshes. Only placements in visible cells
  are spawned. The installed_winter_features_follow_visibility test checks
  picking invariance and removal of a visible cell with its children.

## Asset and presentation boundaries

- `crates/assets` reads trusted local metadata and compressed content. It
  returns CPU geometry, RGBA mip levels, placement records and static map data.
  `zip` opens NPZ members. `npyz` derives typed readers for packed, floating
  point and tree vertices. The model adapter bounds the decoded payload,
  validates indices and converts packed normals and UVs. Numeric fields for
  existing grid and height adapters continue through `uoc-numerics`.
- `crates/rendering/src/scene.rs` takes a static board, a fixed viewer and
  approved friendly tags. It creates Bevy meshes, textures, shared handles
  and the terrain layout. Only projected identities and the current visible
  mask drive spawning. Asset loading never receives a simulation session.
- `apps/game/src/scene.rs` separates runtime ownership from the static
  inputs and gives the returned friendly labels to the HUD. Cross-crate
  integration fixtures live beside this adapter.

Implement `FigureSource::load` in `crates/rendering/src/art.rs` or a provider
module. Register providers at the call to `figures::install` in the renderer.
Return `Ok(None)` for unsupported tags and an error for corrupt resources.
The first provider returning a figure wins. Meshes and materials are shared
per unique tag. The installed catalog selects the scenario package or base
for unpackaged scenarios.

For scenery implement `BoardArt` and wrap it in `BoardSkin`. The scenery
adapter in `uoc-assets` selects verified variants. Visibility and picking
stay with the projected board. Earlier GPU captures predate this split.

## Friendly unit figures

The fixed preview seat receives only its own initial display tags from
`ScenarioDefinition.initial_units`. Placement overrides and campaign
identities are resolved in `scenario_rasters/battle.rs:284–319`. A model
requires the matching viewer and a projected `VisibleKey::OwnUnit`.
Enemy contacts never resolve through the catalog. Child meshes inherit
the meshless parent's visibility and transform. Clicking a child selects
the corresponding unit. The HUD reads the friendly name from the local English catalog.

St. Vith has 17 friendly placements with four installed DLC10 model tags.
The loader uses `dlc10/assets/models/<tag>_meta.yml` and its NPZ and DDS
references. The base homonyms can select placeholder meshes and textures.
A single material covers the merged Panzer turret and body. Infantry
formations use three instances, matching the formation angles in
`decompiled/uoc2/common/decompiled_unit_object.py:30–37,97–105` and spacing
in `base/config/constants.yml`. The actor scale is normalized to the
loaded map row pitch. Facing is a diagnostic choice.
Original heading, animation, upgrades, reinforcements and other packages
remain UNVERIFIED. Unsupported units, contacts, HQs and objectives use flags. Only selection gets a ring.

The installed_figures_follow_projected_units_only test verifies turret and
body counts, child selection, the HUD name, projected movement, cleanup and
contact isolation. Local Vulkan captures are in generated-game-assets/st-vith-models.

## Static campaign gallery

```sh
./scripts/game-local --campaign _packages/dlc10/data/campaigns/ardennes.usc
```

This entry point opens a separate 2D gallery without a battle session. Left
and right arrows select pages, equals and minus zoom, WASD pans, Home resets
the view, and H toggles hatching. Hover selects the last covered layer.
Campaign branch alternatives from segments_in and tokens_in are browsable
independently. The gallery makes no progression decisions. Pages with the
same backdrop and ordered mask references appear once. Labels and cinematic
scripts are outside this preview.

The camera, placement, border and reference UV rectangle come from
base/config/campaign_render.yml. See decompiled_campaign_renderer.py
lines 39–91 and the selected cinematics/*/campaign_map.yml. An inverse
plane projection maps the paper image to the mask coordinates. Alignment,
palette, line weights and transition timing are UNVERIFIED visual choices.

The gallery uses a right-handed view. The camera rotation maps local +Z to
the target direction and −Y to the up reference. The view rows are the unit
right vector, the corrected up vector and the negative forward vector. The
translation moves the eye to the origin in this basis. A degenerate basis
or a non-finite plane fails the projection, as does an absolute plane
determinant below `1e-7`. The overhead map fixture checks the inverse at
a 2:1 viewport aspect ratio and rejects an eye on the map plane.

The CPU computes a bounded eight-neighbor signed chamfer distance. RG8Unorm
stores source coverage and distance in eighth-pixel units centered at 128.
The WESL material composites up to four layers in declared order. Equal PNG
bytes reuse CPU fields across adjacent requests. Later pages build masks
on a worker. Transitions temporarily retain two GPU arrays (about 81 MiB
each at 3366 by 3164), then release the former handle. Only pages sharing
a backdrop interpolate. Stage changes do not represent a simulated front.

## Converted local assets

Run `./scripts/game-local` to open Sonnenwende with models and textures from
`local-game-assets`, even when the original installation exists. To choose
another scenario, pass `--battle _packages/…` relative to that root.
The launcher leaves the default source for other development tools unchanged.

Sonnenwende uses europe_10, snow and the Axis seat followed by the Soviet
seat (DLC10 ardennes.usc/scenarios/sonnenwende/main.yml). Local IDs are
Allies 1, Axis 2 and Soviet 3. The preview and terminal import all seven
take_hold locations and the unit_kill goal from objectives.yml. A unit
target has no map marker. Its identity stays inside the simulation.
The terminal's goals command reports earned objective prestige.

From the workspace root, explicitly select the converted installation when
the original installation also exists. The preview still needs the matching
generated Parquet data. Omit UOC_AUDIO for silent operation.

```sh
UOC_SOURCE_ROOT="$PWD/local-game-assets" UOC_AUDIO=_packages/base/assets/music/Hollow.opus ./scripts/dev cargo run --locked -p uoc-game -- --battle _packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith
```

The adapter resolves DDS references to sibling KTX2 files first. Missing
conversions fall back to the original filename. Corrupt conversions fail.
Basis Universal decodes diffuse maps to sRGB RGBA8 in memory. Meshes retain
the mip chain. For friendly figures, the optional ns_map
reference selects textures/model_ns as in decompiled/engine/gl/decompiled_model.py
lines 114–134. The ger_pz_dlc10 metadata names panzer_normal_ns.dds.
Following convert_dds.sh, a single linear texture supplies tangent-space RGB
normals and alpha specular strength. Bevy generates tangents. Missing maps
retain diffuse shading. Original lighting and normal orientation are UNVERIFIED. Building the transcoder requires libclang (Nix bindgenHook).

UOC_AUDIO selects a single trusted file relative to the same installation.
For a short WAV use _packages/base/assets/sounds/DM_AirAttack.wav.
Playback uses mpv on PATH and defaults to one play. On Unix, K toggles
pause, M toggles mute, minus and equals adjust volume, and L toggles looping
during playback. A private socket pair carries commands. The preview stops
the player on exit.
It has no relationship to battle events. No audio is embedded or exported.
