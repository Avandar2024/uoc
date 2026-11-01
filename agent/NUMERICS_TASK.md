# Agent task: numerical layer (interfaces only)

1. Read `docs/NUMERICAL_ARCHITECTURE.md`, `docs/SOURCE_EVIDENCE.md`, `docs/TYPE_BOUNDARIES.md`.
2. Do not add `petgraph`, graph aliases, or transitively petgraph-based graph utilities by design.
3. Keep external numerical libraries isolated in `uoc-numerics`; do not inject floating-point fields into authoritative GameState.
4. `CsrTopology` must never assume `HexId.0` is a dense row number. Validate imported static edges against original scenario fixture before implementing search.
5. Design movement and supply costs as distinct typed data. Do not invent comparison order or replace special 'A'/'A3' costs with constants.
6. Only implement verified rules in later tasks; return `NotImplemented` here.
7. Test layout, offsets, node identity, nonexistent edges, buffer shape, permission boundaries. Run `python3 scripts/check_architecture.py` then cargo checks if Rust is present.
