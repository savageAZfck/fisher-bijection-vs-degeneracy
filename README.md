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
make prove        # build, run all gates, verify artifacts, tamper negatives, deterministic rerun
make prove-toggle # run only the per-layer key flip sweep proof harness
make run          # run experiment and emit both artifact sets
make run-toggle   # run only the per-layer key flip sweep
make verify       # verify SHA256SUMS and structured receipts for both artifact sets
make verify-toggle # verify only the per-layer toggle artifacts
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

## Per-layer key flip sweep (`toggle_distance`, `local`)

The same tool also runs the per-layer key flip sweep for Arms A, B, and C at the same depths, 5 pinned seeds, and 1,000 probes per seed:

- Unperturbed forward pass: all `L` layers use the seed baseline `theta`.
- Perturbation: exactly one key bit `b in 0..63` in exactly one layer `l in 0..L-1` per evaluation, giving `64 * L` coordinates per arm/depth/seed.
- Score: exact integer sum over all 1,000 probes of squared Hamming distance `popcount(y1 xor y0)^2`.
- Sorted ascending: `T1` is the mean of the top `ceil(n/100)` entries (minimum 1), and `T3` is the mean of the bottom `n/2` entries, using outward-rounded 120-bit dyadic intervals from `tools/dyadic.rs`.
- When `T3 == 0`, `T1/T3` is recorded explicitly as undefined with status `undefined_t3_zero` and reason `T3 == 0; T1/T3 is undefined (no epsilon substitution, no zero clamp)`. Exact zero-entry counts are recorded per arm, depth, and seed.
- Arm A is authored directly as a per-layer-keyed `.cy` function for each depth: `rev host fn fisher_stack(st: i64, theta_0: i64, ..., theta_{L-1}: i64) -> i64` with `64 * L` key bits. The source matches the exact wrapping 64-bit XOR, rotation, and modular addition schedule of the per-layer sweep.
- Before any toggle row, each per-layer-keyed Arm A source runs through `coyote-apple check`, `revcheck --tol 0` (requiring `max|Δ| 0.000000`), `therm` (requiring `garbage_bits_max = 0` and `landauer_floor_joules = 0.0`), `rev_emit --json`, `prove` on the per-layer-keyed function (monolithic proof passes at `L = 20`), and `tools/verify_proof_c11` on every proof JSON. Proof JSON files are kept under `artifacts/per_layer_toggle_check/proofs/` with SHA-256 recorded in gate receipts and receipts.json.
- Arm A toggle scores are evaluated from the lowered per-layer-keyed netlist in one bit-sliced pass per probe. Every integer coordinate score is asserted byte-exact against commit `1a846d0` via the pinned `toggle_scores.json` SHA-256 `4548de26e7a35674221d50a00c4d885056a135259404ca69b96525a07c2aa829`, including the Arm A `L = 20` geometric mean interval and range.
- Outputs are under `artifacts/per_layer_toggle_check/` with `SHA256SUMS`; one-byte tamper negative controls cover netlists, proof JSON, scores, summary, and probes in `tests/prove_per_layer_toggle_check.sh`.

Measured `L = 20` 5-seed geometric mean and `[min, max]` range from the pinned run:

- Arm A reversible: geometric mean interval `6.1952980487759742..6.1952980487759743`, range `[5.8690145894313320, 6.5910781506761944]`, zero entries `0`. Reference value: `6.21`.
- Arm B irreversible: `T1/T3` undefined at `L = 20` (`0/5` defined seeds), zero entries `5,581 / 6,400` coordinates, all 5 seeds have `> 50%` zeros; `L = 8, 12, 16, 20` all have `> 50%` zeros and `0` defined seeds. Reference: undefined with `> 50%` zeros from `L = 8` onward.
- Arm C HaPPY GF(2): geometric mean interval `4.9339920287636686..4.9339920287636687`, range `[3.9245677940205820, 6.7260716230045826]`, zero entries `0`. Reference value: `4.96`.

## License and boundary

- This repository is limited to the benchmark harness (`Makefile`, `README.md`, `tests/prove_fisher_bijection.sh`, `tests/prove_per_layer_toggle_check.sh`, `tools/fisher_experiment.rs`, `tools/dyadic.rs`, `tools/sha256.rs`), the standalone C11 proof checker (`tools/verify_proof.c` and pinned `tools/verify_proof_c11`), and emitted artifacts under `artifacts/fisher_bijection_vs_degeneracy/` and `artifacts/per_layer_toggle_check/`.
- `tools/verify_proof.c` is copied verbatim from `coyote-apple/tools/verify_proof.c`. The unchanged Coyote-Apple license and copyright notice are included in `LICENSE`.
- No internal compiler lowering passes from `coyote-apple` are copied into this repository. The harness invokes an external `coyote-apple` binary and verifies only its emitted sources, netlists, logs, and proof receipts.

## Artifacts

- `artifacts/fisher_bijection_vs_degeneracy/diagonals.json` — full 240-config × 64-entry sorted diagonals and per-config metrics.
- `artifacts/fisher_bijection_vs_degeneracy/summary.json` — compact per-arm/control/depth summaries, regressions, threshold verdicts, gate receipts, digests.
- `artifacts/fisher_bijection_vs_degeneracy/receipts.json` — digest receipt for coyote binary, C11 checker, probes, netlists, full Fisher JSON, and summary.
- `artifacts/fisher_bijection_vs_degeneracy/SHA256SUMS` — pinned hashes for every emitted source, netlist, log, probe table, and JSON artifact.
- `artifacts/fisher_bijection_vs_degeneracy/netlists/` and `sources/` — emitted Arm A netlists and `.cy` sources.
- `tests/prove_fisher_bijection.sh` — includes one-byte tamper negative controls for netlists, Fisher JSON, summary JSON, and probe table, plus deterministic rerun check.
- `artifacts/per_layer_toggle_check/` — per-layer key flip sweep `toggle_scores.json` (all 68,160 exact integer coordinate scores), `summary.json` (T1/T3 intervals, undefined statuses, exact zero counts, L=20 geometric means and ranges, reference assertion against commit `1a846d0`, gate receipts, digests), `receipts.json`, `SHA256SUMS`, probes, per-layer-keyed Arm A `.cy` sources, emitted netlists, proof JSON files under `proofs/`, logs, and C11 verifier logs.
- `tests/prove_per_layer_toggle_check.sh` — fail-closed proof harness for the sweep, including gate log checks, structured artifact verification, one-byte tamper negative controls, and deterministic rerun.
