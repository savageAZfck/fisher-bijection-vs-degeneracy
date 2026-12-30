Deep extension check
===================
Width W=64 bits, key bits=64 per layer, 5 pinned seeds, 1000 probes/seed,
SplitMix64 probe schedule, exact integer score sums, outward-rounded 120-bit
dyadic intervals for every ratio.  No Python and no floating-point math in
score accumulations or interval ratios.

Paper T1 rule: top floor(n/100) entries (min 1), reported as floor rule.
Ceiling rule: top ceil(n/100) entries, reported separately.
T3 rule: mean of bottom floor(n/2) entries.

Arm A extension:
  Depths L in {24, 32, 48, 64, 96, 128}; per-layer-keyed .cy source with
  theta_0..theta_{L-1}.  Every depth is gated by check, revcheck --tol 0
  (max|Delta| 0.000000), therm (garbage 0, Landauer floor 0.0),
  rev_emit --json, prove, and tools/verify_proof_c11.  Monolithic proofs run
  at L <= 64 with a 15 s target prover budget; L = 96 and L = 128 use
  proven single-layer step kernels because the monolithic call exceeds that
  target budget.  Netlist sample checks cross-check baseline and toggled
  coordinates.
  The reported peak is at L = 48 near 8.7 and L = 128 is near 6.0.

Arm B L=64:
  Irreversible AND/XOR per-layer-keyed stack authored in .cy and executed
  with coyote-apple check and run.  The .cy program computes all 4096 scores
  per seed with exact integer arithmetic; every score is cross-checked
  against exact source semantics.  Per seed: exact zero count, T1/T3 status
  (undefined_t3_zero when T3 == 0), Gini G, relative effective rank r/n,
  and top-1% mass m1.  Threshold check: all 5 seeds satisfy G > 0.7,
  r/n < 0.05, and m1 > 0.4.

Old-depth metrics:
  G, r/n, and m1 are computed across L in {2, 3, 4, 6, 8, 12, 16, 20} for
  the full per-layer sweep.  Recomputed old score JSON is byte-exact to the
  pinned reference.  Arm B crosses G > 0.7 for all seeds first at L = 8;
  any seed and the 5-seed geometric mean cross G > 0.7 at L = 6.

Fail-closed verification:
  SHA256SUMS pins every file.  receipts.json pins summary/scores/probes/
  netlists/proofs/source.  Verification checks structured metrics and
  replays every monolithic and step proof with tools/verify_proof_c11.
  One-byte tampering of a netlist, proof, summary, scores file, or probes
  fails with non-zero exit.

Blind review export:
  --export-blind-review <out_dir> copies the review supplement, strips local
  /Users/ paths, author names, handles, repo URLs, compiler product names,
  and 64-hex cross-file SHA-256 digests, then fails closed on a post-export
  grep for adamclark, savageAZfck, coyote, or /Users/.
