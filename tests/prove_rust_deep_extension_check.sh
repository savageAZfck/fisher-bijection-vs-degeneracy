#!/usr/bin/env bash
# prove_rust_deep_extension_check.sh - fail-closed pure-Rust deep extension test.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
BIN="$ROOT/build/fisher_experiment"
OUT="$ROOT/artifacts/deep_extension_check_rust"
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

echo "== prove_rust_deep_extension_check: pure Rust recomputation, verify, tamper, rerun =="
rm -rf "$OUT"
RUNLOG="$LOGDIR/rust_deep_extension_run.log"
# Deliberately point COYOTE at a missing path: this mode must not use coyote-apple.
COYOTE=/nonexistent/coyote-apple "$BIN" --rust-deep-extension-only --rust-deep-out "$OUT" > "$RUNLOG" 2>&1 || {
    tail -100 "$RUNLOG" >&2
    fail "pure-Rust deep extension test failed"
}
need "$RUNLOG"
grep -Fq 'RUST_DEEP_START depths=[24, 32, 48, 64, 96, 128] armB_l64_depth=64 probes=5000 seeds=5 implementation=pure_rust_no_coyote_no_cy_gates' "$RUNLOG" || fail "missing rust deep start receipt"
grep -Fq 'RUST_OLD_SWEEP PASS pinned_sha256=4548de26e7a35674221d50a00c4d885056a135259404ca69b96525a07c2aa829 byte_exact=true' "$RUNLOG" || fail "old sweep not byte-exact in pure Rust"
grep -Fq 'RUST_DEEP_EQUIVALENCE scores_byte_exact_to_cy=true scores_sha256=6e77e1badd1ab146e4771138b9013d17baaac2b828e8f9966c6fd3141fd82b8d' "$RUNLOG" || fail "rust scores not byte-exact to .cy artifact"
grep -Fq 'RUST_ARM_B_L64_CHECK all_seeds_G_gt_0.7=true all_seeds_r_over_n_lt_0.05=true all_seeds_m1_gt_0.4=true' "$RUNLOG" || fail "Arm B L64 thresholds failed in pure Rust"
grep -Fq 'all_three_criteria_all_seeds=true' "$RUNLOG" || fail "Arm B L64 all criteria failed in pure Rust"
grep -Fq 'RUST_ARM_A_PEAK floor_peak_depth=48' "$RUNLOG" || fail "Arm A peak depth != 48 in pure Rust"
grep -Fq 'L48_near_8.7=true L128_near_6.0=true' "$RUNLOG" || fail "Arm A peak/reference values failed in pure Rust"
grep -Fq 'RUST_OLD_ARM_B_CROSSING first_depth_all_seeds_gt_0.7=8 first_depth_any_seed_gt_0.7=6 first_depth_geometric_mean_gt_0.7=6' "$RUNLOG" || fail "old Arm B crossing missing in pure Rust"
grep -Fq 'PASS rust_deep_extension' "$RUNLOG" || fail "missing final pure-Rust deep PASS line"
[ "$(grep -c '^RUST_ARM_B_L64 seed=' "$RUNLOG" || true)" = 5 ] || fail "expected 5 pure-Rust Arm B seed rows"
[ "$(grep -c '^RUST_ARM_A depth=' "$RUNLOG" || true)" = 6 ] || fail "expected 6 pure-Rust Arm A depth rows"

for f in summary.json deep_extension_scores.json probes.tsv receipts.json README.txt SHA256SUMS; do
    need "$OUT/$f"
done
for pat in '"schema":"orbit-rev.fisher-deep-extension-rust-summary/1"' \
           '"implementation":"pure_rust"' \
           '"paper_t1_rule":"floor(n/100), max 1"' \
           '"ceiling_t1_rule_reported_separately":"ceil(n/100), max 1"' \
           '"new_armA_depths":[24, 32, 48, 64, 96, 128]' \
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
           '"old_byte_exact_match":true' \
           '"rust_scores_match_cy_byte_exact":true' \
           '"deep_scores_byte_exact":true' \
           '"rust_deep_scores_sha256":"6e77e1badd1ab146e4771138b9013d17baaac2b828e8f9966c6fd3141fd82b8d"' \
           '"t1_t3_status":"undefined_t3_zero"' \
           '"top1_mass_floor"' \
           '"relative_effective_rank"' \
           '"gini"'; do
    grep -Fq "$pat" "$OUT/summary.json" || fail "rust deep summary missing $pat"
done
for pat in '"schema":"orbit-rev.fisher-deep-extension-rust-receipts/1"' \
           '"probe_table_sha256":"44bc71e2cfdcdbe035d75e1fd7838105a7b59eb3302b8493bb560505d607ff77"' \
           '"deep_scores_json_sha256":"6e77e1badd1ab146e4771138b9013d17baaac2b828e8f9966c6fd3141fd82b8d"' \
           '"rust_scores_match_cy_byte_exact":true'; do
    grep -Fq "$pat" "$OUT/receipts.json" || fail "rust deep receipts missing $pat"
done
grep -Fq '"zero_count_by_seed":[3918,3965,3877,3949,3934]' "$OUT/summary.json" || fail "rust deep Arm B zero counts mismatch"
[ "$(shasum -a 256 "$OUT/deep_extension_scores.json" | awk '{print $1}')" = 6e77e1badd1ab146e4771138b9013d17baaac2b828e8f9966c6fd3141fd82b8d ] || fail "rust deep scores file hash mismatch"
[ "$(shasum -a 256 "$OUT/probes.tsv" | awk '{print $1}')" = 44bc71e2cfdcdbe035d75e1fd7838105a7b59eb3302b8493bb560505d607ff77 ] || fail "rust deep probes file hash mismatch"
if cmp -s "$OUT/deep_extension_scores.json" artifacts/deep_extension_check/deep_extension_scores.json; then :; else fail "rust deep scores JSON differs from .cy artifact bytes"; fi

"$BIN" --verify-rust-deep-extension-artifacts "$OUT" > "$LOGDIR/rust_deep_extension_verify.log" 2>&1 || fail "rust deep artifact verification failed"
echo "PASS pure-Rust deep extension artifacts verified"

tamper_one_byte() {
    local label="$1"
    local rel="$2"
    local dir="$TMP/$label"
    cp -R "$OUT" "$dir"
    printf '\001' | dd of="$dir/$rel" bs=1 seek=100 conv=notrunc 2>/dev/null
    if "$BIN" --verify-rust-deep-extension-artifacts "$dir" > "$TMP/${label}.out" 2>&1; then
        fail "tampered rust deep $rel was accepted (expected non-zero exit)"
    fi
    grep -Fq 'FISHER_EXPERIMENT FAIL' "$TMP/${label}.out" || fail "rust deep tamper $rel failed without fail-closed message"
    echo "PASS negative control: one-byte tamper of rust deep $rel rejected (rc!=0)"
}
tamper_one_byte scores_tamper deep_extension_scores.json
tamper_one_byte summary_tamper summary.json
tamper_one_byte probes_tamper probes.tsv
tamper_one_byte receipts_tamper receipts.json
tamper_one_byte readme_tamper README.txt

before="$(shasum -a 256 "$OUT/SHA256SUMS" | awk '{print $1}')"
"$BIN" --rust-deep-extension-only --rust-deep-out "$OUT" > "$LOGDIR/rust_deep_extension_run_repro.log" 2>&1 || fail "deterministic pure-Rust deep rerun failed"
after="$(shasum -a 256 "$OUT/SHA256SUMS" | awk '{print $1}')"
[ "$before" = "$after" ] || fail "rust deep SHA256SUMS changed across deterministic rerun: $before != $after"
"$BIN" --verify-rust-deep-extension-artifacts "$OUT" > "$LOGDIR/rust_deep_extension_verify_repro.log" 2>&1 || fail "reproduced rust deep artifacts failed verification"
echo "PASS deterministic rerun: rust deep SHA256SUMS $after unchanged"
echo "== prove_rust_deep_extension_check PASS =="
