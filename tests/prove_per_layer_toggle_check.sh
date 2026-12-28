#!/usr/bin/env bash
# prove_per_layer_toggle_check.sh - fail-closed per-layer key flip sweep harness.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
COYOTE="${COYOTE:-$HOME/coyote-apple/target/release/coyote-apple}"
BIN="$ROOT/build/fisher_experiment"
OUT="$ROOT/artifacts/per_layer_toggle_check"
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

echo "== prove_per_layer_toggle_check: build, gate, sweep, verify, tamper =="
rm -rf "$OUT"
RUNLOG="$LOGDIR/per_layer_toggle_run.log"
"$BIN" --toggle-only --toggle-out "$OUT" --coyote "$COYOTE" --c11-checker "$ROOT/tools/verify_proof_c11" > "$RUNLOG" 2>&1 || {
    tail -100 "$RUNLOG" >&2
    fail "per-layer toggle experiment failed"
}
need "$RUNLOG"
grep -Fq 'HAPPY_EXACT network_tensors=6 boundary_qubits=20 bulk_qubits=6 stabilizer_generators=26 rank=26' "$RUNLOG" || fail "missing HaPPY exact network receipt"
[ "$(grep -c '^Arm A per-layer-keyed gate PASS' "$RUNLOG" || true)" = 8 ] || fail "expected 8 Arm A per-layer-keyed gate PASS rows"
grep -Fq 'FAIL_CLOSED Arm A per-layer-keyed revcheck/therm/rev_emit/prove/C11 all PASS before per-layer toggle rows' "$RUNLOG" || fail "missing fail-closed barrier receipt"
grep -Fq 'PASS per_layer_toggle' "$RUNLOG" || fail "missing final PASS line"
grep -Fq 'TOGGLE_L20 arm=armA_reversible status=defined' "$RUNLOG" || fail "missing L=20 Arm A defined row"
grep -Fq 'TOGGLE_L20 arm=armB_irreversible status=undefined' "$RUNLOG" || fail "missing L=20 Arm B undefined row"
grep -Fq 'TOGGLE_L20 arm=armC_happy_gf2 status=defined' "$RUNLOG" || fail "missing L=20 Arm C defined row"
grep -Fq 'TOGGLE_L20 arm=armB_irreversible status=undefined geometric_mean=undefined range=undefined zero_count_total=' "$RUNLOG" || fail "Arm B L=20 must record undefined geometric mean and range"
grep -Fq 'zeros_gt_half_all_seeds=true reference=undefined with >50% zeros from L=8 onward' "$RUNLOG" || fail "Arm B L=20 must record >50% zeros"
for L in 8 12 16 20; do
    grep -Eq "^TOGGLE_DEPTH arm=armB_irreversible depth=$L .*zero_fraction_gt_half_all_seeds=true defined_seeds=0 t1_t3_status=undefined$" "$RUNLOG" \
        || fail "Arm B L=$L must be undefined with >50% zeros per seed"
done

need "$OUT/summary.json"
need "$OUT/toggle_scores.json"
need "$OUT/receipts.json"
need "$OUT/probes.tsv"
need "$OUT/SHA256SUMS"
for pat in '"width_bits":64' '"key_bits":64' '"probe_count_per_seed":1000' '"seed_count":5' \
           '"depths":[2, 3, 4, 6, 8, 12, 16, 20]' '"zero_count_by_seed":' \
           '"t1_t3_undefined_reason":"T3 == 0; T1/T3 is undefined (no epsilon substitution, no zero clamp)"' \
           '"reference":{"commit":"1a846d0"' '"byte_exact_match":true' \
           '"arm_a_l20_geometric_mean_lo":"6.1952980487759742e0"' \
           '"arm_a_l20_geometric_mean_hi":"6.1952980487759743e0"' \
           '"arm_a_l20_range_lo":"5.8690145894313320e0"' \
           '"arm_a_l20_range_hi":"6.5910781506761944e0"' \
           '"arm_a_source":"per-layer-keyed .cy function' \
           '"reference_nikolai_nedovodin"' '"l20_report"' '"by_arm_depth"'; do
    grep -Fq "$pat" "$OUT/summary.json" || fail "summary missing $pat"
done
[ "$(grep -o '"zero_count_by_seed":' "$OUT/summary.json" | wc -l | tr -d ' ')" = 27 ] || fail "expected 24 by_arm_depth plus 3 l20_report zero_count_by_seed rows"
[ "$(grep -o '"arm":' "$OUT/toggle_scores.json" | wc -l | tr -d ' ')" = 120 ] || fail "expected 120 toggle score configs"
[ "$(grep -o '"coordinate":' "$OUT/toggle_scores.json" | wc -l | tr -d ' ')" = 68160 ] || fail "expected 68160 coordinate rows"
[ "$(grep -o '"t1_t3_status":"undefined_t3_zero"' "$OUT/toggle_scores.json" | wc -l | tr -d ' ')" = 24 ] || fail "expected 24 undefined T3==0 configs"
for pat in '"revcheck_pass":true' '"max_diff_zero":true' '"garbage_bits_max":0' '"therm_verdict_pass":true' \
           '"prove_pass":true' '"c11_verify_pass":true' '"prove_equiv_forward":true' \
           '"prove_reversing_restores_every_wire":true'; do
    n="$(grep -oF "$pat" "$OUT/summary.json" | wc -l | tr -d ' ')"
    [ "$n" = 8 ] || fail "expected 8 '$pat' toggle gate receipts, got $n"
done
for pat in '"coyote_apple_binary":' '"c11_checker_binary":' '"c11_checker_source":' '"probe_table":' \
           '"full_toggle_scores_json":' '"netlists":'; do
    grep -Fq "$pat" "$OUT/summary.json" || fail "toggle summary missing digest $pat"
done
grep -Fq '"summary_json_sha256":' "$OUT/receipts.json" || fail "toggle receipts missing summary digest"
grep -Fq '"full_toggle_scores_json_sha256":' "$OUT/receipts.json" || fail "toggle receipts missing score digest"
for L in 2 3 4 6 8 12 16 20; do
    for kind in check revcheck rev_emit therm prove verify_proof; do
        need "$OUT/logs/armA_L${L}.${kind}.log"
    done
    grep -Fq 'garbage_bits_max": 0' "$OUT/logs/armA_L${L}.rev_emit.log" || fail "L$L garbage_bits_max != 0"
    grep -Fq 'landauer_floor_joules": 0.0' "$OUT/logs/armA_L${L}.rev_emit.log" || fail "L$L landauer != 0"
    grep -Fq 'max|Δ| 0.000000' "$OUT/logs/armA_L${L}.revcheck.log" || fail "L$L revcheck max_diff != 0"
    grep -Fq 'PASS verify_proof' "$OUT/logs/armA_L${L}.verify_proof.log" || fail "L$L C11 verify_proof failed"
    need "$OUT/netlists/armA_L${L}.net.json"
    need "$OUT/proofs/armA_L${L}.proof.json"
    need "$OUT/sources/armA_L${L}.cy"
    grep -Fq 'rev host fn fisher_stack(st: i64, theta_0: i64' "$OUT/sources/armA_L${L}.cy" || fail "L$L source missing theta_0 per-layer key"
    grep -Fq ", theta_$((L - 1)): i64" "$OUT/sources/armA_L${L}.cy" || fail "L$L source missing final per-layer key theta_$((L - 1))"
    if grep -Fq 'fisher_stack(st: i64, theta: i64' "$OUT/sources/armA_L${L}.cy"; then
        fail "L$L source still uses shared-key signature"
    fi
done

"$BIN" --verify-toggle-artifacts "$OUT" > "$LOGDIR/per_layer_toggle_verify.log" 2>&1 || fail "toggle artifact verification failed"
echo "PASS per-layer toggle artifacts verified (SHA256SUMS + structured receipts + 8 proved Arm A kernels)"

tamper_one_byte() {
    local label="$1"
    local rel="$2"
    local dir="$TMP/$label"
    cp -R "$OUT" "$dir"
    printf '\001' | dd of="$dir/$rel" bs=1 seek=100 conv=notrunc 2>/dev/null
    if "$BIN" --verify-toggle-artifacts "$dir" > "$TMP/${label}.out" 2>&1; then
        fail "tampered toggle $rel was accepted (expected non-zero exit)"
    fi
    grep -Fq 'FISHER_EXPERIMENT FAIL' "$TMP/${label}.out" || fail "toggle tamper $rel failed without fail-closed message"
    echo "PASS negative control: one-byte tamper of toggle $rel rejected (rc!=0)"
}
tamper_one_byte net_tamper netlists/armA_L2.net.json
tamper_one_byte proof_tamper proofs/armA_L2.proof.json
tamper_one_byte scores_tamper toggle_scores.json
tamper_one_byte summary_tamper summary.json
tamper_one_byte probes_tamper probes.tsv

before="$(shasum -a 256 "$OUT/SHA256SUMS" | awk '{print $1}')"
"$BIN" --toggle-only --toggle-out "$OUT" --coyote "$COYOTE" --c11-checker "$ROOT/tools/verify_proof_c11" > "$LOGDIR/per_layer_toggle_run_repro.log" 2>&1 || fail "deterministic toggle rerun failed"
after="$(shasum -a 256 "$OUT/SHA256SUMS" | awk '{print $1}')"
[ "$before" = "$after" ] || fail "toggle SHA256SUMS changed across deterministic rerun: $before != $after"
"$BIN" --verify-toggle-artifacts "$OUT" > "$LOGDIR/per_layer_toggle_verify_repro.log" 2>&1 || fail "reproduced toggle artifacts failed verification"
echo "PASS deterministic rerun: toggle SHA256SUMS $after unchanged"
echo "== prove_per_layer_toggle_check PASS =="
