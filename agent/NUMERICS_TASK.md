# Numerical and topology task

Read `docs/NUMERICAL_ARCHITECTURE.md` and follow `AGENTS.md` plus the applicable milestone. Keep numerical backends behind `uoc-numerics`; use project-owned typed CSR topology. Do not add `petgraph`, leak backend types across crate boundaries, or invent gameplay formulas. Keep unverified kernels/search explicitly unimplemented.

Acceptance: architecture checks reject forbidden dependencies; typed CSR structure, identity, and invalid-edge tests pass. Report actual commands and results.
