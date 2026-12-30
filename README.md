# Fisher Bijection vs Degeneracy

Standalone fail-closed experiment comparing matched reversible, irreversible, and holographic-stabilizer layered stacks on the Fisher Information Matrix diagonal spectrum.

## Stack constraints

- Pure Rust experiment tool (`tools/fisher_experiment.rs`, `tools/deep_extension.rs`, `tools/dyadic.rs`, `tools/sha256.rs`) and `coyote-apple` `.cy` kernels.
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
make prove-deep   # run only the deep extension proof harness
make prove-rust-deep # run only the pure-Rust deep extension test harness
make run          # run experiment and emit all artifact sets
make run-toggle   # run only the per-layer key flip sweep
make run-deep     # run only the deep extension sweep, Arm B L=64, and old-depth metrics
make run-rust-deep # run the same deep extension test in pure Rust (no coyote-apple or .cy gates)
make verify       # verify SHA256SUMS and structured receipts for all artifact sets
make verify-toggle # verify only the per-layer toggle artifacts
make verify-deep  # verify only the deep extension artifacts with C11 proof replay
make verify-rust-deep # verify only the pure-Rust deep extension artifacts
make export-blind-review # export the sanitized blind review supplement to artifacts/blind_review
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

## Deep extension check

The deep extension uses the same 5 pinned seeds, 1,000 probes per seed, SplitMix64 probe schedule, and exact integer score sums as the per-layer toggle sweep. T1 uses the paper `floor(n/100)` rule (minimum 1); the ceiling rule `ceil(n/100)` is reported separately for every depth. Every ratio is an outward-rounded 120-bit dyadic interval.

- **Arm A extension (`L ∈ {24, 32, 48, 64, 96, 128}`)**: per-layer-keyed `rev host fn fisher_stack(st, theta_0, ..., theta_{L-1})` `.cy` kernels are created and gated with `check`, `revcheck --tol 0`, `therm`, `rev_emit --json`, `prove`, and `tools/verify_proof_c11`. Monolithic proofs run at `L <= 64` with a 15 s target prover budget. Because the monolithic `L = 96` and `L = 128` calls exceed that target budget, those depths are decomposed into 63 proven single-layer step kernels (`step_00..step_62`, rotation period 63) with a pinned `armA_L*.proof_receipt.json` bundle; C11 replays every step proof. Netlist sample checks cross-check baseline and toggled coordinates.
- **Arm B at `L = 64` (4,096 coordinates per seed)**: an irreversible per-layer-keyed AND/XOR stack is authored in `.cy` and run through `coyote-apple check` and `coyote-apple run`. The `.cy` program computes all 4,096 exact integer scores per seed with closed-form bitwise propagation; all 20,480 scores are cross-checked against the exact Rust evaluator.
- **Old depths `L ∈ {2, 3, 4, 6, 8, 12, 16, 20}`**: G, r/n, and m1 are recomputed across the full per-layer sweep; the old score table is asserted byte-exact against pinned SHA-256 `4548de26e7a35674221d50a00c4d885056a135259404ca69b96525a07c2aa829`.
- **Fail-closed artifacts**: results are under `artifacts/deep_extension_check/` with `SHA256SUMS`, `receipts.json`, `summary.json`, `deep_extension_scores.json`, `sources/`, `netlists/`, `proofs/`, `logs/`, and `probes.tsv`. `--verify-deep-extension-artifacts` rejects missing/extra files, digest mismatches, malformed receipts, and C11 proof failures. `tests/prove_deep_extension_check.sh` adds one-byte tamper negative controls and a deterministic rerun check.

Measured Arm A extension 5-seed geometric mean and `[min, max]` range (paper floor rule; ceiling rule in parentheses in the summary JSON):

| L | coordinates | geometric mean | [min, max] | ceiling geometric mean |
|---|---:|---:|---:|---:|
| 24 | 1,536 | `6.8660030821786640` | `[6.3766289479912975, 7.2597820616869282]` | `6.8519148520554132` |
| 32 | 2,048 | `7.4966747541152636` | `[7.2274170406660779, 7.7761740824084098]` | `7.4827980539463176` |
| 48 | 3,072 | `8.6578430904161467` | `[8.2854545458208176, 9.1155094301370359]` | `8.6444772592139123` |
| 64 | 4,096 | `8.1137507462880699` | `[7.4548867129277384, 8.6905458870351412]` | `8.1028373749384226` |
| 96 | 6,144 | `6.7836145868361139` | `[6.3430781627102123, 7.2627689386599680]` | `6.7803995525011714` |
| 128 | 8,192 | `5.9935295512232329` | `[5.5934541682660508, 6.4042756658124604]` | `5.9916219032968625` |

The peak is at `L = 48` (`8.6578430904161467`, near `8.7`), and `L = 128` is `5.9935295512232329` (near `6.0`).

Measured Arm B at `L = 64` per seed (all T1/T3 statuses are `undefined_t3_zero`):

| seed | zero count | Gini G | r/n | m1 (floor / ceiling) | G > 0.7 | r/n < 0.05 | m1 > 0.4 |
|---:|---:|---:|---:|---:|:---:|:---:|:---:|
| 0 | 3,918 | `0.9707880108` | `0.0282446369` | `0.4923076923 / 0.5046153846` | yes | yes | yes |
| 1 | 3,965 | `0.9786140688` | `0.0209715433` | `0.6330645161 / 0.6370967742` | yes | yes | yes |
| 2 | 3,877 | `0.9638746995` | `0.0345752226` | `0.4102564103 / 0.4205128205` | yes | yes | yes |
| 3 | 3,949 | `0.9758520233` | `0.0232992517` | `0.5992509363 / 0.6029962547` | yes | yes | yes |
| 4 | 3,934 | `0.9736118862` | `0.0261325281` | `0.5079365079 / 0.5206349206` | yes | yes | yes |

All 5 seeds satisfy `G > 0.7`, `r/n < 0.05`, and `m1 > 0.4` under both the floor and ceiling rules.

Old-depth Arm B Gini crossing from the recomputed per-layer sweep: per-seed first crossing depths are `[6, 6, 8, 6, 6]`; all five seeds exceed `G > 0.7` first at `L = 8`, while any seed and the 5-seed geometric mean exceed `G > 0.7` at `L = 6`. The 5-seed geometric mean Gini rises from `0.3578474111` at `L = 2` to `0.9137745006` at `L = 20`.

## Pure-Rust deep extension test

The same deep extension test is also available as a pure-Rust computation with no `coyote-apple` call and no `.cy` gates:

```sh
./build/fisher_experiment --rust-deep-extension-only --rust-deep-out artifacts/deep_extension_check_rust
./build/fisher_experiment --verify-rust-deep-extension-artifacts artifacts/deep_extension_check_rust
```

It uses the same 5 pinned seeds, 1,000 probes per seed, SplitMix64 schedule, exact integer score sums, paper floor T1 rule plus separate ceiling rule, and exact dyadic interval ratios. It computes Arm A at `L ∈ {24, 32, 48, 64, 96, 128}`, Arm B at `L = 64` (4,096 coordinates per seed), and old-depth `G`, `r/n`, and `m1` across `L ∈ {2, 3, 4, 6, 8, 12, 16, 20}`.

The pure-Rust run reproduces the `.cy` results byte-exact:

- Arm A floor geometric means: `6.8660`, `7.4967`, `8.6578` (peak at `L = 48`), `8.1138`, `6.7836`, `5.9935` (near `6.0` at `L = 128`).
- Arm B `L = 64`: zero counts `3,918 / 3,965 / 3,877 / 3,949 / 3,934`; all `undefined_t3_zero`; all 5 seeds pass `G > 0.7`, `r/n < 0.05`, and `m1 > 0.4`.
- Old-depth Arm B crossing: per-seed first `G > 0.7` depths `[6, 6, 8, 6, 6]`; all seeds at `L = 8`, any seed and geometric mean at `L = 6`.
- `deep_extension_scores.json` is byte-exact to `artifacts/deep_extension_check/deep_extension_scores.json` with SHA-256 `6e77e1badd1ab146e4771138b9013d17baaac2b828e8f9966c6fd3141fd82b8d`; the probe table matches SHA-256 `44bc71e2cfdcdbe035d75e1fd7838105a7b59eb3302b8493bb560505d607ff77`; old toggle scores match pinned SHA-256 `4548de26e7a35674221d50a00c4d885056a135259404ca69b96525a07c2aa829`.
- Artifacts live under `artifacts/deep_extension_check_rust/` with `SHA256SUMS`; `tests/prove_rust_deep_extension_check.sh` adds one-byte tamper negative controls and a deterministic rerun check.

### Blind review export

```sh
./build/fisher_experiment --export-blind-review <out_dir>
```

Copies the review supplement (`README.md`, `artifacts/deep_extension_check/README.txt`, `summary.json`, `receipts.json`, `deep_extension_scores.json`, `sources/`, and `logs/`) and sanitizes local `/Users/...` paths, author names, handles, repository URLs, compiler product names, and 64-hex cross-file SHA-256 digests. It fails closed if the post-export scan finds `adamclark`, `savageAZfck`, `coyote`, or `/Users/`.

## License and boundary

- This repository is limited to the benchmark harness (`Makefile`, `README.md`, `tests/prove_fisher_bijection.sh`, `tests/prove_per_layer_toggle_check.sh`, `tests/prove_deep_extension_check.sh`, `tests/prove_rust_deep_extension_check.sh`, `tools/fisher_experiment.rs`, `tools/deep_extension.rs`, `tools/dyadic.rs`, `tools/sha256.rs`), the standalone C11 proof checker (`tools/verify_proof.c` and pinned `tools/verify_proof_c11`), and emitted artifacts under `artifacts/fisher_bijection_vs_degeneracy/`, `artifacts/per_layer_toggle_check/`, `artifacts/deep_extension_check/`, and `artifacts/deep_extension_check_rust/`.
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
- `artifacts/deep_extension_check/` — deep extension results: `summary.json` (Arm A `L ∈ {24, 32, 48, 64, 96, 128}` floor and ceiling geometric means and ranges, Arm B `L = 64` per-seed metrics, old-depth G/r/n/m1 and crossing depths, gate and step-proof receipts), `deep_extension_scores.json`, `receipts.json`, `SHA256SUMS`, `probes.tsv`, per-layer-keyed `.cy` sources, netlists, monolithic and step proof JSON files, step decomposition receipt bundles, and gate logs.
- `tests/prove_deep_extension_check.sh` — fail-closed deep extension harness, including monolithic and step-kernel proof checks, Arm B `.cy` cross-check, old-depth pinned byte-exact check, one-byte tamper negative controls, blind review export grep test, and deterministic rerun.
- `artifacts/deep_extension_check_rust/` — pure-Rust deep extension test output (`summary.json`, `deep_extension_scores.json`, `probes.tsv`, `receipts.json`, `README.txt`, `SHA256SUMS`) with byte-exact scores matching the `.cy` artifact.
- `tests/prove_rust_deep_extension_check.sh` — fail-closed pure-Rust deep extension harness, including `.cy` byte-exact cross-check, old-depth pinned check, one-byte tamper negative controls, and deterministic rerun.
