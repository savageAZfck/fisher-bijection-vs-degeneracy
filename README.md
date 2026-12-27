# Fisher Bijection vs Degeneracy

Standalone fail-closed experiment comparing matched reversible, irreversible, and holographic-stabilizer layered stacks on the Fisher Information Matrix diagonal spectrum.

## Stack constraints

- Pure Rust experiment tool (`tools/fisher_experiment.rs`, `tools/dyadic.rs`, `tools/sha256.rs`) and `coyote-apple` `.cy` kernels.
- Zero Python, zero LLVM, zero Clang, zero Xcode, zero MLX, zero CoreML, zero MPS, zero Accelerate, zero external scientific or solver libraries.
- Exact integer delta accumulations and outward-rounded 120-bit dyadic interval arithmetic for every Fisher entry and summary ratio.
- Standalone C11 proof checker source is `tools/verify_proof.c`; `tools/verify_proof_c11` is the pinned prebuilt checker binary, so no C compiler is invoked at runtime.

## Protocol

- Width `W = 64` bits, parameter count `P = 64`, 5 fixed seeds, 1,000 deterministic probe inputs per seed.
- Depths `L ∈ {2, 3, 4, 6, 8, 12, 16, 20}`.
- Two controls: `matched_depth` (same `L`, same shared parameter table and parameterized word-gate count) and `matched_emitted_gate_count` (Arm B/C repeat parameterized word gates so `2*W*steps` matches Arm A's lowered `rev_emit` netlist gate count within `<= W` bits).
- Arm A (reversible): zero-garbage NOT/CNOT/Toffoli layered stack authored as `rev host fn` in `.cy`, lowered with `rev_emit`, checked with `revcheck --tol 0`, `therm` (`garbage_bits_max = 0`, `landauer_floor_joules = 0.0`), `prove`, and `tools/verify_proof.c` / prebuilt C11 checker before any Fisher row is accepted.
- Arm B (irreversible control): matched shared parameter table using AND/XOR gates that permit state collisions.
- Arm C (holographic stabilizer control): exact GF(2) HaPPY pentagon star-patch encoding layer stack ported from `hologram-rev/tools/happy_qec.rs` (6 perfect tensors, 20 boundary qubits, 6 bulk qubits, 26 stabilizer generators, rank 26, encoder rank 6, 64×64 GF(2) encoding matrix rank 64).
- Fisher diagonal: `F_ii = (1/M) Σ_m popcount(δ_i(x_m))² · (1 + (ln 3)²)`, with `δ_i(x_m) = y(θ xor e_i, x_m) xor y(θ, x_m)` and fixed binary-symmetric readout head `p(match) = 3/4`, `p(mismatch) = 1/4`.
- Tier partition on sorted ascending `F_ii`: Tier 3 bottom 50% (32 entries), Tier 2 middle 49% (31), Tier 1 top 1% (1).
- Outputs: `T1/T3`, `log(T1/T3)`, Gini, top-1% Fisher mass, effective rank, OLS `R²` and slope of `log(T1/T3)` against `sqrt(L)`; threshold `T1/T3 > 100` checked explicitly.

## Run

Requirements: Rust (`rustc`) and `coyote-apple` binary. Override the coyote path with `COYOTE=/path/to/coyote-apple`.

```sh
make prove      # build, run all gates, verify artifacts, tamper negatives, deterministic rerun
make run        # run experiment and emit artifacts
make verify     # verify SHA256SUMS and structured receipts
```

## Measured result

From the pinned run in `artifacts/fisher_bijection_vs_degeneracy/`:

- **No arm clears `T1/T3 > 100` at any depth.**
- Matched-depth control:
  - Arm A reversible: `T1/T3` `1.12–1.60`, effective rank `62.1→63.9`, slope `-0.122`, `R² 0.974` — flat/negative, not positive `sqrt(L)` scaling.
  - Arm B irreversible: `T1/T3` `3.38–9.29`, effective rank `51.6→42.6`, slope `+0.166`, `R² 0.338` — weak/refuted linear fit; total `71,540` state collisions with collisions at every depth.
  - Arm C HaPPY GF(2): `T1/T3` `38.8→1.05`, effective rank `25.5→64.0`, slope `-0.946`, `R² 0.652` — negative slope.
- Matched emitted-gate-count control:
  - Arm A: same source kernel rows.
  - Arm B: `T1/T3` `7.19–10.2`, slope `-0.00514`, `R² 0.0024` — flat.
  - Arm C: `T1/T3` `1.02–1.03`, slope `-0.00133`, `R² 0.255` — flat.

The dichotomy threshold is refuted by this parameterization: state-space collisions and modest Fisher concentration appear in Arm B, but not `T1/T3 > 100`; no arm shows positive `sqrt(L)` scaling.

## License and boundary

- This repository is limited to the benchmark harness (`Makefile`, `README.md`, `tests/prove_fisher_bijection.sh`, `tools/fisher_experiment.rs`, `tools/dyadic.rs`, `tools/sha256.rs`), the standalone C11 proof checker (`tools/verify_proof.c` and pinned `tools/verify_proof_c11`), and emitted artifacts under `artifacts/fisher_bijection_vs_degeneracy/`.
- `tools/verify_proof.c` is copied verbatim from `coyote-apple/tools/verify_proof.c`. The unchanged Coyote-Apple license and copyright notice are included in `LICENSE`.
- No internal compiler lowering passes from `coyote-apple` are copied into this repository. The harness invokes an external `coyote-apple` binary and verifies only its emitted sources, netlists, logs, and proof receipts.

## Artifacts

- `artifacts/fisher_bijection_vs_degeneracy/diagonals.json` — full 240-config × 64-entry sorted diagonals and per-config metrics.
- `artifacts/fisher_bijection_vs_degeneracy/summary.json` — compact per-arm/control/depth summaries, regressions, threshold verdicts, gate receipts, digests.
- `artifacts/fisher_bijection_vs_degeneracy/receipts.json` — digest receipt for coyote binary, C11 checker, probes, netlists, full Fisher JSON, and summary.
- `artifacts/fisher_bijection_vs_degeneracy/SHA256SUMS` — pinned hashes for every emitted source, netlist, log, probe table, and JSON artifact.
- `artifacts/fisher_bijection_vs_degeneracy/netlists/` and `sources/` — emitted Arm A netlists and `.cy` sources.
- `tests/prove_fisher_bijection.sh` — includes one-byte tamper negative controls for netlists, Fisher JSON, summary JSON, and probe table, plus deterministic rerun check.
