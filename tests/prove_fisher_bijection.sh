#!/usr/bin/env bash
# prove_fisher_bijection.sh - fail-closed Fisher bijection-vs-degeneracy harness.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
COYOTE="${COYOTE:-$HOME/coyote-apple/target/release/coyote-apple}"
BIN="$ROOT/build/fisher_experiment"
OUT="$ROOT/artifacts/fisher_bijection_vs_degeneracy"
LOGDIR="$ROOT/artifacts/logs"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$LOGDIR" "$ROOT/build"

fail() { echo "FAIL: $*" >&2; exit 1; }
need() { [ -s "$1" ] || fail "missing or empty file: $1"; }

if [ ! -x "$BIN" ]; then
    rustc -O --edition 2021 tools/fisher_experiment.rs -o "$BIN" > "$LOGDIR/fisher_build.log" 2>&1 || {
        cat "$LOGDIR/fisher_build.log" >&2
        fail "build fisher_experiment failed"
    }
fi

echo "== prove_fisher_bijection: build, prove, run, verify, tamper =="
rm -rf "$OUT"
RUNLOG="$LOGDIR/fisher_bijection_run.log"
"$BIN" --out "$OUT" --original-only --coyote "$COYOTE" --c11-checker "$ROOT/tools/verify_proof_c11" > "$RUNLOG" 2>&1 || {
    tail -80 "$RUNLOG" >&2
    fail "fisher_experiment failed"
}
need "$RUNLOG"
grep -Fq 'HAPPY_EXACT network_tensors=6 boundary_qubits=20 bulk_qubits=6 stabilizer_generators=26 rank=26' "$RUNLOG" || fail "missing HaPPY exact network receipt"
[ "$(grep -c '^Arm A gate PASS' "$RUNLOG" || true)" = 8 ] || fail "expected 8 Arm A gate PASS rows"
grep -Fq 'FAIL_CLOSED Arm A revcheck/therm/rev_emit/prove/C11 all PASS before Fisher rows' "$RUNLOG" || fail "missing fail-closed barrier receipt"
grep -Eq '^ARM_B_COLLISIONS total=[1-9][0-9]* ' "$RUNLOG" || fail "Arm B collisions not proven non-zero"
grep -Fq 'PASS fisher_experiment' "$RUNLOG" || fail "missing final PASS line"

need "$OUT/summary.json"
need "$OUT/diagonals.json"
need "$OUT/receipts.json"
need "$OUT/probes.tsv"
need "$OUT/SHA256SUMS"
for pat in '"threshold":100' '"width_bits":64' '"parameter_count":64' '"seed_count":5' '"probes_per_seed":1000' \
           '"topology":"happy_star_patch_central_plus_5_leaves"' '"gf2_encoding_matrix_rank":64' \
           '"arm_b_collision_total":'; do
    grep -Fq "$pat" "$OUT/summary.json" || fail "summary missing $pat"
done
grep -Eq '"arm_b_collision_total":[1-9][0-9]*' "$OUT/summary.json" || fail "summary arm_b_collision_total <= 0"
for pat in '"revcheck_pass":true' '"max_diff_zero":true' '"garbage_bits_max":0' '"therm_verdict_pass":true' \
           '"prove_pass":true' '"c11_verify_pass":true' '"prove_equiv_forward":true' \
           '"prove_reversing_restores_every_wire":true'; do
    n="$(grep -oF "$pat" "$OUT/summary.json" | wc -l | tr -d ' ')"
    [ "$n" = 8 ] || fail "expected 8 '$pat' receipts, got $n"
done
# Digests required by the protocol are present and pinned.
for pat in '"coyote_apple_binary":' '"c11_checker_binary":' '"c11_checker_source":' '"probe_table":' \
           '"full_diagonals_json":' '"netlists":'; do
    grep -Fq "$pat" "$OUT/summary.json" || fail "summary missing digest $pat"
done
grep -Fq '"summary_json_sha256":' "$OUT/receipts.json" || fail "receipts missing summary digest"
grep -Fq '"full_diagonals_json_sha256":' "$OUT/receipts.json" || fail "receipts missing full Fisher JSON digest"
# Full per-entry arrays cover 2 controls x 3 arms x 8 depths x 5 seeds and 64 entries each.
[ "$(grep -o '"control":"' "$OUT/diagonals.json" | wc -l | tr -d ' ')" = 240 ] || fail "diagonals config count != 240"
[ "$(grep -o '"delta_sq_sum":' "$OUT/diagonals.json" | wc -l | tr -d ' ')" = 15360 ] || fail "diagonals entry count != 240*64"
# Full source logs are emitted; verify the fail-closed logs directly too.
for L in 2 3 4 6 8 12 16 20; do
    for kind in check revcheck rev_emit therm prove verify_proof; do
        need "$OUT/logs/armA_L${L}.${kind}.log"
    done
    grep -Fq 'garbage_bits_max": 0' "$OUT/logs/armA_L${L}.rev_emit.log" || fail "L$L garbage_bits_max != 0"
    grep -Fq 'landauer_floor_joules": 0.0' "$OUT/logs/armA_L${L}.rev_emit.log" || fail "L$L landauer != 0"
    grep -Fq 'max|Δ| 0.000000' "$OUT/logs/armA_L${L}.revcheck.log" || fail "L$L revcheck max_diff != 0"
    grep -Fq 'PASS verify_proof' "$OUT/logs/armA_L${L}.verify_proof.log" || fail "L$L C11 verify_proof failed"
    need "$OUT/netlists/armA_L${L}.net.json"
done
# Threshold and sqrt(L) scaling verdicts are plain and non-empty for every arm/control.
[ "$(grep -o '"threshold_analysis":' "$OUT/summary.json" | wc -l | tr -d ' ')" = 6 ] || fail "missing threshold analysis rows"
[ "$(grep -o '"sqrt_L_scaling":' "$OUT/summary.json" | wc -l | tr -d ' ')" = 6 ] || fail "missing sqrt scaling rows"
[ "$(grep -o '"clears_gt_100":' "$OUT/diagonals.json" | wc -l | tr -d ' ')" = 240 ] || fail "missing per-config threshold flags"
[ "$(grep -o '"straddles_100":' "$OUT/diagonals.json" | wc -l | tr -d ' ')" = 240 ] || fail "missing per-config threshold straddle flags"
[ "$(grep -o '"log_t1_t3":' "$OUT/diagonals.json" | wc -l | tr -d ' ')" = 240 ] || fail "missing per-config log T1/T3"

# Valid artifact verification must pass.
"$BIN" --verify-artifacts "$OUT" > "$LOGDIR/fisher_verify.log" 2>&1 || fail "valid artifact verification failed"
echo "PASS fisher artifacts verified (SHA256SUMS + structured receipts + 8 proved Arm A kernels)"

# Negative controls: overwrite exactly one byte in an emitted netlist / Fisher JSON.
tamper_one_byte() {
    local label="$1"
    local rel="$2"
    local dir="$TMP/$label"
    cp -R "$OUT" "$dir"
    printf 'X' | dd of="$dir/$rel" bs=1 seek=100 conv=notrunc 2>/dev/null
    if "$BIN" --verify-artifacts "$dir" > "$TMP/${label}.out" 2>&1; then
        fail "tampered $rel was accepted (expected non-zero exit)"
    fi
    grep -Fq 'FISHER_EXPERIMENT FAIL' "$TMP/${label}.out" || fail "tamper $rel failed without fail-closed message"
    echo "PASS negative control: one-byte tamper of $rel rejected (rc!=0)"
}
tamper_one_byte net_tamper netlists/armA_L2.net.json
tamper_one_byte fisher_tamper diagonals.json
tamper_one_byte summary_tamper summary.json
tamper_one_byte probes_tamper probes.tsv

# Deterministic rerun: same pinned seeds and sources must yield the exact same manifest.
before="$(shasum -a 256 "$OUT/SHA256SUMS" | awk '{print $1}')"
"$BIN" --out "$OUT" --original-only --coyote "$COYOTE" --c11-checker "$ROOT/tools/verify_proof_c11" > "$LOGDIR/fisher_bijection_run_repro.log" 2>&1 || fail "deterministic rerun failed"
after="$(shasum -a 256 "$OUT/SHA256SUMS" | awk '{print $1}')"
[ "$before" = "$after" ] || fail "SHA256SUMS changed across deterministic rerun: $before != $after"
"$BIN" --verify-artifacts "$OUT" > "$LOGDIR/fisher_verify_repro.log" 2>&1 || fail "reproduced artifacts failed verification"
echo "PASS deterministic rerun: SHA256SUMS $after unchanged"
echo "== prove_fisher_bijection PASS =="
