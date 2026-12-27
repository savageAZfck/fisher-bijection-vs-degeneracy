Fisher bijection-vs-degeneracy experiment
========================================
Width W=64 bits, parameter count P=64, 5 pinned seeds, 1000 probes/seed.
Depths L in [2, 3, 4, 6, 8, 12, 16, 20].
Controls: matched_depth (same L and 2L parameterized word gates) and
matched_emitted_gate_count (Arm B/C repeat parameterized word gates so
2*W*steps matches Arm A rev_emit netlist gate count within <= W bits).
Arms: A reversible .cy NOT/CNOT/Toffoli-lowered stack (rev fn);
B irreversible AND/XOR stack; C exact GF(2) HaPPY pentagon star-patch
encoding layer stack (ported from hologram-rev happy_qec.rs).
Fisher: F_ii = mean_m popcount(delta_i(x_m))^2 * (1+(ln 3)^2), with exact
integer delta popcounts and outward-rounded 120-bit dyadic intervals.
Tiers: bottom 50%=32 (Tier 3), middle 49%=31 (Tier 2), top 1%=1 (Tier 1).
Gate receipts: Arm A checked with revcheck --tol 0, therm, prove, and the
pinned standalone C11 checker tools/verify_proof_c11 before Fisher rows.
Negative control: --verify-artifacts checks SHA256SUMS and receipts; one-byte
tamper of a netlist or Fisher JSON exits non-zero.
