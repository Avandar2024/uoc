# v0.3 typed architecture delta

- Introduced uoc-observation owned sanitized data crate; planning depends only on domain+observation.
- Introduced uoc-runtime as the only Bevy owner of authoritative SimulationSession; presentation no longer imports simulation.
- Replaced caller-supplied GameCommand actor with immutable untrusted ActionIntent; borrowed PlayerSeat mints IssuedCommand internally.
- Introduced private Validated and Prepared stages prior to commit; eliminated public apply/undo APIs, StatePatch constructors and mutable Session.read.
- Kept atomic StateDelta internals in uoc-simulation and UI feedback as safe codes.
- Added compile_fail doctests, checker allowlist and CI enforcement; no rules or fog policies invented.
- Source-specific AI/command evidence retained from v0.2.
