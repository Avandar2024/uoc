# Game asset storage assessment

Measured locally against the explicitly selected `local-game-assets/` package
copy. This is an engineering assessment, not permission to redistribute the
original assets. Values below describe this one installation, not every mod or
package version.

## Inventory and exact duplicates

SHA-256 was computed over every file. MiB means 1,048,576 bytes.

| Extension | Files | Original MiB | Unique MiB |
| --- | ---: | ---: | ---: |
| NPZ | 18,995 | 978.2 | 861.9 |
| DDS | 1,362 | 810.7 | 573.1 |
| PNG | 8,260 | 391.0 | 280.2 |
| OGG | 49 | 318.5 | 189.0 |
| CSV | 1,439 | 162.3 | 158.7 |
| OTF | 6 | 109.8 | 109.8 |
| WAV | 164 | 41.4 | 41.4 |
| YAML | 16,641 | 29.1 | 26.5 |
| All files | 55,614 | 2,851.4 | 2,250.2 |

Exact duplicates account for approximately 601 MiB in the working tree. Git
LFS uses content-addressed objects, so identical files are already deduplicated
in the local LFS object store; they remain separate paths in a checkout.

## Limited compression trial

Each row independently compressed the ten largest files of that extension with
`zstd -3 -c` (all six files for OTF). This is a size-biased sample, not a
projection for the complete installation. Inputs were unchanged.

| Extension | Sample MiB | Zstd MiB | Ratio |
| --- | ---: | ---: | ---: |
| CSV | 7.75 | 3.02 | 0.390 |
| YAML | 8.09 | 1.54 | 0.191 |
| NPZ | 18.23 | 16.81 | 0.922 |
| DDS | 160.00 | 79.22 | 0.495 |
| PNG | 30.25 | 30.22 | 0.999 |
| WAV | 7.45 | 4.67 | 0.626 |
| OTF | 109.76 | 91.18 | 0.831 |

A separate random sample of 300 NPZ archives contained 718 ZIP-deflate entries
and 24 stored entries, reinforcing that NPZ is generally already compressed.

The PNG result above only measures an outer zstd layer; it does not measure a
different image codec. A second trial encoded the ten largest PNGs plus 20
deterministically sampled PNGs as lossless WebP using ImageMagick with
`webp:lossless=true` and `webp:exact=true`. Of 30 files, all 30 encoded and
decoded to identical 16-bit RGBA sample streams, one output was not smaller,
and total size went from 34,535,638 to 21,189,938 bytes (61.36%). This is a
small size-biased sample, not a full-corpus estimate; image metadata and other
consumers were not verified. WebP's lossless channels are 8-bit; conversion
must reject or separately handle inputs that need higher precision. See the
[WebP lossless specification](https://developers.google.com/speed/webp/docs/webp_lossless_bitstream_specification)
and [encoder options](https://imagemagick.org/webp/).

## Recommended integration

1. Keep the original paths and bytes as import evidence. The existing loaders
   consume YAML and NPZ and do not consume a compressed bundle. Deleting or
   renaming them now would break those workflows.
2. Prototype a derived, lossless asset bundle using zstd with an explicit
   versioned index, original path, uncompressed size and content hash. A shared
   blob index can avoid writing duplicate content. Benchmark random reads,
   decompression memory, creation time and whole-dataset size before adopting it.
3. Prioritize CSV and DDS as candidates for a lossless bundle, because the
   limited trial found substantial savings. DDS should remain in its existing
   GPU texture format inside the bundle; bundle decompression must not silently
   alter pixels or texture metadata.
4. Prototype lossless WebP for compatible PNGs, retaining source files when
   WebP is larger or cannot preserve required pixels, color profile or metadata.
   Ensure each actual loader supports the output and compare decoded content.
   Keep NPZ unchanged unless whole-corpus measurements justify a change. Do not
   transcode OGG, PNG or DDS to a lossy format without explicit visual or audio
   acceptance criteria. The trial above did not measure OGG transcoding.
5. Switch runtime loaders to the derived bundle and verify byte-for-byte
   round-trips before removing any checkout copy. Keep LFS and licensing
   decisions independent of the encoding decision.

## Whole-PNG conversion result

`python3 -u scripts/convert_png_assets.py local-game-assets generated-game-assets --workers 8`
generated an image-only derivative tree and a path mapping in `manifest.json`.
Of 8,260 PNG paths, 8,251 produced smaller WebP files with matching decoded
RGBA16 sample hashes; nine retained PNG because WebP was not smaller. Logical
PNG bytes went from 410,002,146 to 300,505,707 (26.7% less). Content-identical
derivatives use hard links; the local derivative tree occupied approximately
213 MiB in this run. The source LFS assets are unchanged. PNG metadata has not
been certified for use from WebP; originals remain the metadata authority.

The derived directory is ignored and reproducible, and is not a complete game
package: non-PNG assets are not copied and original `.png` references have not
been rewritten. A runtime asset resolver and metadata handling remain necessary
before replacing the source assets or claiming a smaller working tree.

## Whole-NPZ Parquet audit

Repeat the read-only audit with `nix develop -c python3 -u scripts/verify_npz_parquet.py local-game-assets generated-parquet-assets`.
All 18,995 original paths matched the manifest and the Parquet file inventory.
For every archive the audit checked source SHA-256, both file sizes, and the
ordered names and exact payload bytes of all non-directory ZIP members. No
pickle evaluation is needed. This verifies member preservation, not a byte-for-byte
reconstruction of the ZIP container or compatibility with runtime NPZ loaders.

Logical bytes (excluding manifest) went from 1,025,721,045 to 916,079,955,
about 10.7% smaller overall, although 2,429 individual paths grew. These are
per-path totals, not disk usage after hard-link deduplication.

## Warm-cache map-array read trial

```sh
p=_packages/base/data/maps/europe_10/game_data
nix develop -c python3 scripts/benchmark_map_assets.py local-game-assets/$p generated-parquet-assets/$p
```

Seven fresh Python processes per format loaded all 14 arrays from seven files,
with alternating format order. Each process primed the filesystem cache and
imported its dependencies before timing. The array names, dtypes, shapes and
logical bytes were hashed after timing and matched across all runs. Median
read times were 27.40 ms (NumPy NPZ) and 16.30 ms (Polars Parquet plus NumPy
NPY decoding). Median process peak RSS, including imports, was 55.6 and 169.0
MiB respectively. These figures describe this map and machine, not cold startup,
a Rust loader, or a complete game frame. Parquet is the selected map-array
format. The installed-map search (`scripts/test_progress.py --mode map`) reads
`terrain.npz.parquet`, `rivers.npz.parquet`, `roads.npz.parquet`, and
`rail.npz.parquet` from one absolute `UOC_MAP_PARQUET_DIR` (the derived map's
`game_data` directory). `UOC_MAP_YML`, `UOC_GAME_CONFIG`, and `UOC_TERRAIN_DIR`
still point to original YAML metadata. This search has no NPZ fallback.

Scenario initialization uses `InitialControl::load_parquet` to read
`playable.npz.parquet` (boolean mask) and `own.npz.parquet` (unsigned phase
indices, 255 for unowned) from the same selected scenario directory. To run
both the tutorial_5 import and the controlled-search integration check, use the
roots below. The one-step controlled search uses the Louisiana terrain, river, road and rail
rasters plus base `config/terrain` and `config/game.yml`. It selects an owned
neighborhood with defined terrain and unambiguous edges, and checks that a
featured edge differs from destination terrain cost alone. `ScenarioRasters::load_initial_objects` reads the selected map’s feature tiles,
filters cities to playable cells and bridges to at least one positionable endpoint,
and applies supported `bridges.yml` map entries. In `tutorial_93`, `[54,47,0]`
is a Louisiana permanent bridge, but its entry with `in_repair: false` means
**destroyed**, not usable (`decompiled_map_objects.py:get_all_bridges`). The control
suite checks that the baseline still contains the edge after bootstrap while the
supply infrastructure reports no usable bridge there. `tutorial_5` has no such
override. `st_vith` loads one completed `gamelike` pontoon at [47,55,2] alongside two destroyed permanent bridges. The `installed_st_vith_pontoon_reaches_supply` bootstrap test queries `StateInfrastructure`: the pontoon returns `Bridge::Pontoon`; [47,56,0] and [50,59,2] remain permanent baseline edges but both return `Bridge::None`. The same test evaluates both directions of the minor river edge (no traffic), with explicit dry weather and no stragglers. The installed pontoon yields movement 2/1, disruption 10; switching only `in_build` to true yields `ExhaustA3`, disruption 10 in both directions. On the complete Ardennes grid topology, a one-point Axis seed cannot supply the opposite Allied bank under installed ownership. With only the landing cell reassigned to Axis in memory, the completed bridge reaches it (field reach 1, disruption 10); an unfinished bridge does not. The earlier `UnverifiedCostPolicy` was traced to edges [47,54,0] and [47,54,1]: river kind and line ID are zero, but their cell's `undef_rivers` line ID is 1274. The generator stores nearby lines separately from resolved edge types (`decompiled_calculate_rivers.py:49-73`). The supply router calls `river_type_between_no_wadi_r` and `get_traffic_between`, which use the resolved river kind, rail ID and road kind, not the `undef_*` arrays. Supply now follows those queries without dropping the diagnostic samples or assigning costs to unknown kinds. Full topology is exercised with a one-point test seed, not a complete opening supply network. Separately, `ScenarioRasters::load_supply_sources` reads explicit typed `supply_sources.yml` records on that same scenario grid in declaration order, with a unique ID per record and multiple records allowed at the same cell. The installed st_vith document declares eleven sources (four Axis, seven Allied), including Axis truck #7 at [53,59]. `entities/data_validation/decompiled_supply.py:8-11` defines the five kinds and value range. Missing files and implicit types do not become empty lists or guessed sources. These are declarations, not active-source filtering or rail propagation. The importer preserves `in_build` (default false) and rejects duplicate or overlapping pontoon edges. A `cities.yml` map entry marks an existing playable city as ruined, without removing the city from the baseline (`decompiled_map_objects.py:10-13,185-198`). This override is exercised with schema-based fixtures: the installed `cities.yml` is localization, not a scenario override. `scripts/test_city_overlay.py` adds a synthetic override in a temporary tutorial_5 source tree; its Natchitoches objective [41,37] remains a baseline city and is the only cell reported ruined by the bootstrapped supply interface. The original tutorial_5 is a no-ruins control. This tests the infrastructure query, not a route-cost change. Repair-in-progress entries and campaign carry-over are not imported. `nordwind` imports a completed pontoon at [171,191,1] and two destroyed permanent bridges. `europe_10` city ID 1942813 occurs in tiles `0032_0045` and `0032_0046`. MapObjects reads objects by tile then filters city cells by playability (`decompiled_map_objects.py:43-62`; tile-local indexing in `decompiled_map_features.py:133-146`). Scenario import still scans all tiles, but checks city IDs only among playable cities; duplicates there remain errors. The full-map audit still rejects the duplicate. Dry weather and
empty stragglers remain test inputs.

```sh
# ScenarioRasters selects the base map by main.yml's map_name (louisiana here).
export UOC_SOURCE_ROOT="$PWD/local-game-assets"
export UOC_PARQUET_ROOT="$PWD/generated-parquet-assets"
nix develop -c python3 -u scripts/test_progress.py --mode control --heartbeat 5
```
