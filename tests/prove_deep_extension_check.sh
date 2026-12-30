#!/usr/bin/env bash
# prove_deep_extension_check.sh - fail-closed deep extension harness.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
COYOTE="${COYOTE:-$HOME/coyote-apple/target/release/coyote-apple}"
BIN="$ROOT/build/fisher_experiment"
OUT="$ROOT/artifacts/deep_extension_check"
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

echo "== prove_deep_extension_check: build, gate, run .cy, verify, tamper, export =="
rm -rf "$OUT"
RUNLOG="$LOGDIR/deep_extension_run.log"
"$BIN" --deep-extension-only --deep-out "$OUT" --coyote "$COYOTE" --c11-checker "$ROOT/tools/verify_proof_c11" > "$RUNLOG" 2>&1 || {
    tail -100 "$RUNLOG" >&2
    fail "deep extension experiment failed"
}
need "$RUNLOG"
grep -Fq 'DEEP_START depths=[24, 32, 48, 64, 96, 128] armB_l64_depth=64 probes=5000 seeds=5' "$RUNLOG" || fail "missing deep start receipt"
grep -Fq 'DEEP_OLD_SWEEP PASS pinned_sha256=4548de26e7a35674221d50a00c4d885056a135259404ca69b96525a07c2aa829 byte_exact=true' "$RUNLOG" || fail "old sweep not byte-exact to pinned reference"
grep -Fq 'ARM_A_STEP_KERNELS PASS count=63 revcheck_tol0=PASS therm=PASS prove=PASS c11=PASS' "$RUNLOG" || fail "missing step kernel gate receipt"
[ "$(grep -c '^Arm A deep gate PASS' "$RUNLOG" || true)" = 6 ] || fail "expected 6 deep Arm A gate PASS rows"
[ "$(grep -c 'prove_mode=step_decomposition' "$RUNLOG" || true)" = 2 ] || fail "expected 2 decomposed deep Arm A proof rows"
grep -Fq 'FAIL_CLOSED deep Arm A check/revcheck/therm/rev_emit/prove/C11 all PASS before deep scores' "$RUNLOG" || fail "missing deep fail-closed barrier"
grep -Fq 'ARM_B_L64_CY PASS' "$RUNLOG" || fail "missing Arm B .cy run receipt"
grep -Fq 'coords_per_seed=4096' "$RUNLOG" || fail "missing Arm B L=64 coordinate count"
grep -Fq 'all_scores_match_exact_semantics=true' "$RUNLOG" || fail "Arm B .cy scores not cross-checked"
grep -Fq 'ARM_B_L64_CHECK all_seeds_G_gt_0.7=true all_seeds_r_over_n_lt_0.05=true all_seeds_m1_gt_0.4=true' "$RUNLOG" || fail "Arm B L=64 thresholds failed"
grep -Fq 'all_three_criteria_all_seeds=true' "$RUNLOG" || fail "Arm B L=64 all criteria failed"
grep -Fq 'ARM_A_EXT_PEAK floor_peak_depth=48' "$RUNLOG" || fail "Arm A peak depth != 48"
grep -Fq 'L48_near_8.7=true L128_near_6.0=true' "$RUNLOG" || fail "Arm A reported peak/near values failed"
grep -Fq 'OLD_ARM_B_CROSSING first_depth_all_seeds_gt_0.7=8 first_depth_any_seed_gt_0.7=6 first_depth_geometric_mean_gt_0.7=6' "$RUNLOG" || fail "Arm B Gini crossing depths missing"
grep -Fq 'PASS deep_extension' "$RUNLOG" || fail "missing final deep PASS line"

need "$OUT/summary.json"
need "$OUT/deep_extension_scores.json"
need "$OUT/receipts.json"
need "$OUT/probes.tsv"
need "$OUT/SHA256SUMS"
need "$OUT/README.txt"
for pat in '"schema":"orbit-rev.fisher-deep-extension-summary/1"' \
           '"paper_t1_rule":"floor(n/100), max 1"' \
           '"ceiling_t1_rule_reported_separately":"ceil(n/100), max 1"' \
           '"new_armA_depths":[24, 32, 48, 64, 96, 128]' \
           '"armB_l64_depth":64' \
           '"all_seeds_G_gt_0.7":true' \
           '"all_seeds_r_over_n_lt_0.05":true' \
           '"all_seeds_m1_gt_0.4":true' \
           '"all_three_criteria_all_seeds":true' \
           '"peak_at_L48":true' \
           '"l48_near_8.7":true' \
           '"l128_near_6.0":true' \
           '"first_depth_all_seeds_gt_0.7":8' \
           '"first_depth_any_seed_gt_0.7":6' \
           '"first_depth_geometric_mean_gt_0.7":6' \
           '"per_seed_first_depth_gt_0.7":[6,6,8,6,6]' \
           '"prove_mode":"monolithic"' \
           '"prove_mode":"step_decomposition"' \
           '"byte_exact_match":true' \
           '"t1_t3_status":"undefined_t3_zero"' \
           '"top1_mass_floor"' \
           '"relative_effective_rank"' \
           '"gini"'; do
    grep -Fq "$pat" "$OUT/summary.json" || fail "deep summary missing $pat"
done
for pat in '"full_deep_scores_json_sha256":' '"summary_json_sha256":' '"probe_table_sha256":' \
           '"netlist_sha256":' '"proof_sha256":' '"arm_b_l64_source_sha256":'; do
    grep -Fq "$pat" "$OUT/receipts.json" || fail "deep receipts missing $pat"
done
[ "$(grep -o '\"prove_mode\":\"monolithic\"' "$OUT/summary.json" | wc -l | tr -d ' ')" = 4 ] || fail "expected 4 monolithic deep gate receipts"
[ "$(grep -o '\"prove_mode\":\"step_decomposition\"' "$OUT/summary.json" | wc -l | tr -d ' ')" = 2 ] || fail "expected 2 step_decomposition gate receipts"
[ "$(grep -o '\"function\":\"step_' "$OUT/summary.json" | wc -l | tr -d ' ')" = 63 ] || fail "expected 63 step proof receipts"

for L in 24 32 48 64 96 128; do
    need "$OUT/sources/armA_L${L}.cy"
    need "$OUT/netlists/armA_L${L}.net.json"
    grep -Fq 'rev host fn fisher_stack(st: i64, theta_0: i64' "$OUT/sources/armA_L${L}.cy" || fail "L$L source missing theta_0"
    grep -Fq ", theta_$((L - 1)): i64" "$OUT/sources/armA_L${L}.cy" || fail "L$L source missing final per-layer key"
    for kind in check revcheck rev_emit therm prove verify_proof; do
        need "$OUT/logs/armA_L${L}.${kind}.log"
    done
    grep -Fq 'garbage_bits_max=0' "$OUT/logs/armA_L${L}.rev_emit.log" || fail "L$L rev_emit garbage != 0"
    grep -Fq 'landauer_floor_joules=0.0' "$OUT/logs/armA_L${L}.rev_emit.log" || fail "L$L rev_emit landauer != 0"
    grep -Fq 'max|Δ| 0.000000' "$OUT/logs/armA_L${L}.revcheck.log" || fail "L$L revcheck max diff != 0"
    if [ "$L" -le 64 ]; then
        need "$OUT/proofs/armA_L${L}.proof.json"
        grep -Fq 'PASS verify_proof' "$OUT/logs/armA_L${L}.verify_proof.log" || fail "L$L C11 verify failed"
        grep -Fq 'prove_mode=monolithic' "$RUNLOG" || fail "missing monolithic gate receipt"
        grep -Fq "Arm A deep gate PASS L=$L prove_mode=monolithic" "$RUNLOG" || fail "L$L missing monolithic prove"
        grep -Fq '✓ pass — machine-checked for all inputs' "$OUT/logs/armA_L${L}.prove.log" || fail "L$L prove log not pass"
    else
        need "$OUT/proofs/armA_L${L}.proof_receipt.json"
        grep -Fq "Arm A deep gate PASS L=$L prove_mode=step_decomposition" "$RUNLOG" || fail "L$L missing decomposition gate receipt"
        grep -Fq 'prove mode=step_decomposition' "$OUT/logs/armA_L${L}.prove.log" || fail "L$L missing decomposition prove receipt"
    fi
done
for i in $(seq -w 0 62); do
    need "$OUT/proofs/step_${i}.proof.json"
done
need "$OUT/sources/armA_step_kernels.cy"
need "$OUT/sources/armB_L64.cy"
need "$OUT/logs/armB_L64.check.log"
need "$OUT/logs/armB_L64.run.log"
grep -Fq 'host fn arm_b_stack(st: i64, theta_0: i64' "$OUT/sources/armB_L64.cy" || fail "Arm B .cy missing per-layer stack"
grep -Fq ', theta_63: i64' "$OUT/sources/armB_L64.cy" || fail "Arm B .cy missing theta_63"
grep -Fq 'ARM_B_SCORE' "$OUT/sources/armB_L64.cy" || fail "Arm B .cy missing score computation"
grep -Fq 'verdict' "$OUT/logs/armA_L128.therm.log" || fail "L128 therm log malformed"

"$BIN" --verify-deep-extension-artifacts "$OUT" --c11-checker "$ROOT/tools/verify_proof_c11" > "$LOGDIR/deep_extension_verify.log" 2>&1 || fail "deep artifact verification failed"
echo "PASS deep extension artifacts verified (SHA256SUMS + structured receipts + C11 proof replay)"

tamper_one_byte() {
    local label="$1"
    local rel="$2"
    local dir="$TMP/$label"
    cp -R "$OUT" "$dir"
    printf '\001' | dd of="$dir/$rel" bs=1 seek=100 conv=notrunc 2>/dev/null
    if "$BIN" --verify-deep-extension-artifacts "$dir" --c11-checker "$ROOT/tools/verify_proof_c11" > "$TMP/${label}.out" 2>&1; then
        fail "tampered deep $rel was accepted (expected non-zero exit)"
    fi
    grep -Fq 'FISHER_EXPERIMENT FAIL' "$TMP/${label}.out" || fail "deep tamper $rel failed without fail-closed message"
    echo "PASS negative control: one-byte tamper of deep $rel rejected (rc!=0)"
}
tamper_one_byte net_tamper netlists/armA_L24.net.json
tamper_one_byte proof_tamper proofs/armA_L24.proof.json
tamper_one_byte step_proof_tamper proofs/step_00.proof.json
tamper_one_byte summary_tamper summary.json
tamper_one_byte scores_tamper deep_extension_scores.json
tamper_one_byte probes_tamper probes.tsv

REV="$TMP/blind_review"
"$BIN" --export-blind-review "$REV" > "$LOGDIR/blind_review_export.log" 2>&1 || fail "blind review export failed"
grep -Fq 'PASS blind_review_export' "$LOGDIR/blind_review_export.log" || fail "missing blind review export PASS"
[ "$(grep -o 'forbidden_matches=0' "$LOGDIR/blind_review_export.log" | wc -l | tr -d ' ')" = 1 ] || fail "blind review export forbidden matches not zero"
need "$REV/README.md"
need "$REV/artifacts/deep_extension_check/summary.json"
need "$REV/artifacts/deep_extension_check/receipts.json"
if grep -R -i -E 'adamclark|savageAZfck|coyote|/Users/' "$REV" > "$TMP/export_grep.out" 2>&1; then
    cat "$TMP/export_grep.out" >&2
    fail "post-export grep found forbidden text"
fi
if grep -R -E '[0-9a-fA-F]{64}' "$REV/artifacts/deep_extension_check/summary.json" "$REV/artifacts/deep_extension_check/receipts.json" > "$TMP/export_sha_grep.out" 2>&1; then
    cat "$TMP/export_sha_grep.out" >&2
    fail "cross-file SHA-256 digest remained in blind review export"
fi
echo "PASS blind review export strips paths, identities, product names, URLs, and digests"

before="$(shasum -a 256 "$OUT/SHA256SUMS" | awk '{print $1}')"
"$BIN" --deep-extension-only --deep-out "$OUT" --coyote "$COYOTE" --c11-checker "$ROOT/tools/verify_proof_c11" > "$LOGDIR/deep_extension_run_repro.log" 2>&1 || fail "deterministic deep rerun failed"
after="$(shasum -a 256 "$OUT/SHA256SUMS" | awk '{print $1}')"
[ "$before" = "$after" ] || fail "deep SHA256SUMS changed across deterministic rerun: $before != $after"
"$BIN" --verify-deep-extension-artifacts "$OUT" --c11-checker "$ROOT/tools/verify_proof_c11" > "$LOGDIR/deep_extension_verify_repro.log" 2>&1 || fail "reproduced deep artifacts failed verification"
echo "PASS deterministic rerun: deep SHA256SUMS $after unchanged"
echo "== prove_deep_extension_check PASS =="
