Per-layer key flip sweep (toggle_distance, local)
================================================
Width W=64 bits, key bits=64 per layer, 5 pinned seeds, 1000 probes/seed.
Depths L in [2, 3, 4, 6, 8, 12, 16, 20].
Arm A is authored directly as a per-layer-keyed .cy function with distinct key
arguments theta_0..theta_{L-1} (64*L key bits total).  Each source is gated by
coyote-apple check, revcheck --tol 0 (max|Delta| 0.000000), therm (zero garbage,
zero Landauer floor), rev_emit --json, prove (per-layer-keyed function, L=20
monolithic proof), and tools/verify_proof_c11 before any toggle row.
Arm A toggle scores are evaluated from the lowered per-layer-keyed netlist;
Arms B and C use the exact Rust per-layer toggle evaluators.
Unperturbed forward pass: all L layers use the seed baseline theta.
Perturbation: exactly one key bit b in 0..63 in exactly one layer l in 0..L-1.
Score per coordinate: exact integer sum over all 1000 probes of squared Hamming
distance popcount(y1 xor y0)^2.  Total coordinates per config: 64*L.
Sorted ascending: T1 = mean of top ceil(n/100) entries (min 1), T3 = mean of
bottom n/2 entries, using outward-rounded 120-bit dyadic intervals.
When T3 == 0, T1/T3 is recorded as undefined (no epsilon, no zero clamp), and
exact zero-entry counts are recorded per arm, depth, and seed.
Reference assertion: all 68160 coordinate scores are byte-exact against commit
1a846d0 (toggle_scores.json SHA-256 pinned), including Arm A L=20 geometric
mean interval 6.1952980487759742..6.1952980487759743 and range
[5.8690145894313320, 6.5910781506761944].
L=20 report: 5-seed geometric mean and [min, max] range per arm, plus reference
Nikolai Nedovodin values (A 6.21, B undefined with >50% zeros from L=8 onward,
C 4.96).
Negative control: --verify-toggle-artifacts checks SHA256SUMS, receipts, proofs;
one-byte tamper of a netlist, proof JSON, or toggle JSON exits non-zero.
