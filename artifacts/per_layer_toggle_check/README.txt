Per-layer key flip sweep (toggle_distance, local)
================================================
Width W=64 bits, key bits=64, 5 pinned seeds, 1000 probes/seed.
Depths L in [2, 3, 4, 6, 8, 12, 16, 20].
Unperturbed forward pass: all L layers use the seed baseline theta.
Perturbation: exactly one key bit b in 0..63 in exactly one layer l in 0..L-1.
Score per coordinate: exact integer sum over all 1000 probes of squared Hamming
distance popcount(y1 xor y0)^2.  Total coordinates per config: 64*L.
Sorted ascending: T1 = mean of top ceil(n/100) entries (min 1), T3 = mean of
bottom n/2 entries, using outward-rounded 120-bit dyadic intervals.
When T3 == 0, T1/T3 is recorded as undefined (no epsilon, no zero clamp), and
exact zero-entry counts are recorded per arm, depth, and seed.
L=20 report: 5-seed geometric mean and [min, max] range per arm, plus reference
Nikolai Nedovodin values (A 6.21, B undefined with >50% zeros from L=8 onward,
C 4.96).  Gate Arm A through revcheck --tol 0, zero garbage bits, prove, and
tools/verify_proof_c11 before accepting any toggle row.
Negative control: --verify-toggle-artifacts checks SHA256SUMS and receipts; a
one-byte tamper of a netlist or toggle JSON exits non-zero.
