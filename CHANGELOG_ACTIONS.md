# v0.6 – Action catalog and rule stubs

- Mapped all 63 recovered `Game` method signatures to public typed `GameAction` variants and `ActionKind` metadata.
- Split 63 explicit failing rule stubs by game domain while leaving the authoritative rule pipeline private.
- Restored `StartTurn { complete }` and separately modeled privileged `DebugEndGame { objectives }`.
- Corrected `SetTrucks` to signed deltas, kept `uvt` distinct from unordered `HexEdge`.
- Removed `LegacyUnmapped` wildcard in favor of exhaustive typed dispatch.
- Added source line, exact parameter strings, phase category, privilege metadata, and inventory checker.
- No rule implementations, Python codec, or combat/movement formulas were added.
