Pure-Rust deep extension test
=============================
Same protocol as deep_extension_check: W=64, 64 key bits/layer, 5 pinned
seeds, 1000 probes/seed, SplitMix64 probe schedule, exact integer score
sums, paper T1 floor(n/100) rule with ceiling rule reported separately,
outward-rounded 120-bit dyadic interval metrics.  Pure Rust only: no
coyote-apple invocation, no .cy gates, no Python, no floating-point score
accumulation or interval ratios.

Arm A pure-Rust floor geometric means:
  L=24   6.8660030821786640e0..6.8660030821786641e0
  L=32   7.4966747541152636e0..7.4966747541152637e0
  L=48   8.6578430904161467e0..8.6578430904161468e0
  L=64   8.1137507462880699e0..8.1137507462880700e0
  L=96   6.7836145868361139e0..6.7836145868361140e0
  L=128  5.9935295512232329e0..5.9935295512232330e0
Arm A peak is L=48 (near 8.7); L=128 is near 6.0.

Arm B L=64 all 5 seeds satisfy G > 0.7, r/n < 0.05, m1 > 0.4; T1/T3 is
undefined_t3_zero for every seed.

Old-depth Arm B crosses G > 0.7 first for all seeds at L=8; any seed and the
5-seed geometric mean cross at L=6.

Equivalence: pure-Rust deep_extension_scores.json is byte-exact to the .cy
artifact (SHA-256 6e77e1badd1ab146e4771138b9013d17baaac2b828e8f9966c6fd3141fd82b8d) and probes match SHA-256 44bc71e2cfdcdbe035d75e1fd7838105a7b59eb3302b8493bb560505d607ff77.  Old toggle scores
recomputed byte-exact to pinned SHA-256 4548de26e7a35674221d50a00c4d885056a135259404ca69b96525a07c2aa829.
