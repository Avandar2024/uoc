# v0.4 — numerical foundation

- Added the isolated `uoc-numerics` scientific computing crate (`ndarray`, `nalgebra`, optional `faer`).
- Added typed CSR static topology with structural validation and allocation-free neighbor reads, without petgraph.
- Added routing, logistics cost, raster, geometry and AI evaluation TRAIT interfaces; no gameplay algorithms were implemented.
- Added deterministic integer cost types; reserved special traversal markers for validation.
- Expanded static architecture checker and Agent instructions to enforce dependency direction and ban petgraph.
- Added Bevy terrain mesh builder contract consuming `uoc-numerics::HeightField` without implementing tile geometry.
- Canonical CSR validates sorted, unique neighbor arcs for reproducible iteration.
