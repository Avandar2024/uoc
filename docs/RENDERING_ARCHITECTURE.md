# Rendering boundary v0.8 — Bevy 0.20.1 / wgpu

## Scope and guiding principle

This renderer is **not** a second `GameState`. It consumes the sanitized `uoc-presentation::ProjectedObject`, `VisibleHex`, `ViewDetails`, `PresentationCue` and `VisibleFrame`. It MUST NOT import simulation, runtime or planning. It cannot infer a hex coordinate from `HexId`. Original source only establishes the existence of heightmaps, view tiles, animated units and map layers; the asset format, tile-to-world mapping, LOD strategy and shader inputs remain **UNVERIFIED**.

## Technology selection

| Area | Framework / format | Decision |
|---|---|---|
| Render pipeline | Bevy 0.20.1 3D + built-in wgpu backend | Retain Bevy's Extract/Prepare/Queue/Render pipeline; do not create a custom RenderGraph prematurely |
| 3D meshes | `Mesh3d`, `MeshMaterial3d<StandardMaterial>` | Typed modern API; shared handles rather than one material per unit |
| Terrain | CPU `HeightField` from `uoc-numerics` (`ndarray`), `TerrainMeshBuilder` interface | Chunked geometry after coordinate/source checks; no per-hex entity requirement |
| Fog | `VisibleFrame` snapshot + fail-closed chunk visibility | Full chunk only if wholly visible; partial chunk **hidden** until a mask-aware GPU material is implemented |
| Unit rendering | existing `ProjectedObject` entities + `RenderPose` + optional `VisualAssetCatalog` | Presentation owns spawn/despawn; renderer only adds visuals |
| Diagnostics | `DiagnosticRenderingPlugin` | Explicitly opt-in shared primitives, a 3D camera and light |
| Animations | bounded `VisualCueQueue` from `PresentationCue` | Playback implementation deferred; never modify rules, do not guess timings |
| Map overlays | `OverlayRegistry` and typed `OverlayLayer` | Reject unseen hex IDs and clear stale revisions; drawing deferred |
| Advanced GPU features | **none yet** | No meshlets, compute culling, custom shaders, asset pipelines or hand-rolled instancing before profiling |

Avoid `petgraph`, reintroducing `GameState`, and adding render-graph plugins without evidence.

## Ordered ECS integration

`BridgeStage::Project` (already deferred and completed) →
`BridgeStage::Animate` / `RenderStage::AttachPose` → `BindMesh` → `Position` → `Visibility` → `Overlays` → `CollectCues`.

- `ProjectedObject` has *ephemeral* Bevy entity IDs. Domain IDs are never replaced by ECS `Entity`.
- `RenderSpatialLayout` is an explicitly supplied static map of `HexId → Vec3`. Accept only trusted, approved display coordinates. Unknown entries result in `RenderPose::Unresolved` and `Visibility::Hidden`.
- `VisualAssetCatalog` contains shared Bevy asset handles. RenderingPlugin works without assets so headless tests need neither a window nor GPU.
- DiagnosticRenderingPlugin is not production artwork; it requires `DefaultPlugins` with input and asset resources. Arrow keys pan the fixed-angle camera, the wheel zooms around its focus, F centers it on the currently outlined marker without changing zoom, and Home restores the initial view. F is a one-time recenter, not a tracking mode. These are diagnostic controls, not a reproduction of the legacy camera. A white wireframe outlines the HUD's inspected object only when the projected marker is bound, visible, and has a resolved render pose. The outline is drawn each frame rather than caching its previous position.
- `TerrainChunkManifest` labels which visible hex IDs belong to each render chunk; partial chunks must be masked by a future material, never shown unconditionally.
- Animation cues describe only the difference between two authorized observations. An animation system cannot infer unseen intermediary locations.

## Explicitly unimplemented

1. World-axis convention and map projection from the legacy game; coordinate conversion must be established from source and data fixtures.
2. Terrain mesh generation, normal/tangent calculation, tileset atlas, height-layer blending, vegetation and chunk paging.
3. Material catalog loading from licensed assets, model pivots, silhouette and unit marker layout.
4. GPU fog masking of partially visible chunks; currently hidden (safe but incomplete).
5. Production camera controls, mouse-to-hex conversion, motion interpolation and overlay geometry. Picking visible object meshes already works in the diagnostic view.
6. GPU performance tuning; first establish budgets and reproducible profiles on representative maps.

These are visible TODO contracts; current debug visuals are not a working game.

## Acceptance checks

- New rendering code has no direct `uoc-simulation`, `uoc-runtime`, or `GameState` references.
- Adding or moving a visible unit changes `RenderPose` in a headless ECS test. Unknown map geometry never displays stale visual data.
- Clearing visibility despawns projected entities and drops stale overlays.
- Every render handle is shared by asset kind rather than allocating per entity.
- No action decisions are made in a render System.
- Run `python3 -u scripts/test_progress.py --mode quick --heartbeat 10`, then `--mode full` in CI.
