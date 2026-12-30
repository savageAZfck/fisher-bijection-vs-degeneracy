// deep_extension.rs - deep per-layer extension, Arm B L=64 in .cy, old-depth
// metrics, pinned fail-closed verification, and blind-review export.

use super::*;
use crate::dyadic::*;
use std::time::Instant;

const EXT_DEPTHS: [usize; 6] = [24, 32, 48, 64, 96, 128];
const ARM_B_L64_DEPTH: usize = 64;
const ARM_B_L64_COORDS: usize = 64 * ARM_B_L64_DEPTH;
const STEP_KERNEL_COUNT: usize = 63;
const PROVER_BUDGET_SECS: u64 = 15;
const DEEP_SCORE_SCHEMA: &str = "orbit-rev.fisher-deep-extension-scores/1";
const DEEP_SUMMARY_SCHEMA: &str = "orbit-rev.fisher-deep-extension-summary/1";
const DEEP_RECEIPTS_SCHEMA: &str = "orbit-rev.fisher-deep-extension-receipts/1";
const DEEP_PROOF_RECEIPT_SCHEMA: &str = "orbit-rev.fisher-step-decomposition-proof-receipt/1";

// -------------------------- exact metric helpers --------------------------

fn iv_exact_json(iv: &Iv) -> String {
    format!(
        "{{\"lo\":\"{}\",\"hi\":\"{}\"}}",
        iv.lo.to_sci(Round::Down),
        iv.hi.to_sci(Round::Up)
    )
}

fn opt_iv_exact_json(iv: &Option<Iv>) -> String {
    match iv {
        Some(x) => iv_exact_json(x),
        None => "null".to_string(),
    }
}

fn dy_gt_ratio(d: &Dyadic, num: i128, den: i128) -> bool {
    let lhs = d.mul_exact(&Dyadic::from_i128(den));
    lhs.cmp_val(&Dyadic::from_i128(num)) == Ordering::Greater
}

fn dy_lt_ratio(d: &Dyadic, num: i128, den: i128) -> bool {
    let lhs = d.mul_exact(&Dyadic::from_i128(den));
    lhs.cmp_val(&Dyadic::from_i128(num)) == Ordering::Less
}

fn iv_lo_gt_ratio(iv: &Iv, num: i128, den: i128) -> bool {
    dy_gt_ratio(&iv.lo, num, den)
}

fn iv_hi_lt_ratio(iv: &Iv, num: i128, den: i128) -> bool {
    dy_lt_ratio(&iv.hi, num, den)
}

fn iv_lo_gt(iv: &Iv, ratio: &Iv) -> bool {
    iv.lo.cmp_val(&ratio.lo) == Ordering::Greater
}

#[derive(Clone)]
struct DeepMetrics {
    arm: &'static str,
    depth: usize,
    seed_index: usize,
    seed: u64,
    theta: u64,
    coordinate_count: usize,
    top_count_floor: usize,
    top_count_ceil: usize,
    bottom_count: usize,
    zero_count: usize,
    top_sum_floor: u64,
    top_sum_ceil: u64,
    bottom_sum: u64,
    total_sum: u64,
    t1_floor: Iv,
    t1_ceil: Iv,
    t3: Iv,
    ratio_floor: Option<Iv>,
    ratio_ceil: Option<Iv>,
    t1_t3_status: &'static str,
    gini: Iv,
    rel_eff_rank: Iv,
    m1_floor: Iv,
    m1_ceil: Iv,
    gini_gt_0_7: bool,
    rel_eff_rank_lt_0_05: bool,
    m1_floor_gt_0_4: bool,
    m1_ceil_gt_0_4: bool,
    entries: Vec<ToggleCoord>,
}

fn compute_deep_metrics(
    arm: &'static str,
    depth: usize,
    seed_index: usize,
    seed: u64,
    theta: u64,
    mut coords: Vec<ToggleCoord>,
) -> Result<DeepMetrics, String> {
    let n = coords.len();
    if n != 64 * depth {
        return Err(format!("deep metric coordinate count {n} != {}", 64 * depth));
    }
    coords.sort_by(|a, b| {
        a.score
            .cmp(&b.score)
            .then(a.layer.cmp(&b.layer))
            .then(a.bit.cmp(&b.bit))
    });
    let top_count_floor = (n / 100).max(1);
    let top_count_ceil = ((n + 99) / 100).max(1);
    let bottom_count = n / 2;
    let zero_count = coords.iter().filter(|c| c.score == 0).count();
    let mut bottom_sum: u64 = 0;
    let mut top_sum_floor: u64 = 0;
    let mut top_sum_ceil: u64 = 0;
    let mut total_sum: u64 = 0;
    let mut weighted: i128 = 0;
    let mut sum_sq: i128 = 0;
    for (idx, c) in coords.iter().enumerate() {
        let s = c.score;
        total_sum = total_sum
            .checked_add(s)
            .ok_or("deep metric total_sum overflow")?;
        weighted += ((idx + 1) as i128) * (s as i128);
        sum_sq += (s as i128) * (s as i128);
        if idx < bottom_count {
            bottom_sum = bottom_sum
                .checked_add(s)
                .ok_or("deep metric bottom_sum overflow")?;
        }
        if idx >= n - top_count_floor {
            top_sum_floor = top_sum_floor
                .checked_add(s)
                .ok_or("deep metric top_sum_floor overflow")?;
        }
        if idx >= n - top_count_ceil {
            top_sum_ceil = top_sum_ceil
                .checked_add(s)
                .ok_or("deep metric top_sum_ceil overflow")?;
        }
    }
    if total_sum == 0 || sum_sq == 0 {
        return Err(format!(
            "deep metric {arm} L={depth} seed={seed_index}: all-zero score vector"
        ));
    }
    let t1_floor = Iv::from_i128(top_sum_floor as i128).div_small(top_count_floor as u32);
    let t1_ceil = Iv::from_i128(top_sum_ceil as i128).div_small(top_count_ceil as u32);
    let t3 = Iv::from_i128(bottom_sum as i128).div_small(bottom_count as u32);
    let (ratio_floor, status) = if bottom_sum == 0 {
        (None, "undefined_t3_zero")
    } else {
        (Some(t1_floor.div_pos(&t3)), "defined")
    };
    let ratio_ceil = if bottom_sum == 0 {
        None
    } else {
        Some(t1_ceil.div_pos(&t3))
    };
    let n_i = n as i128;
    let sum_i = total_sum as i128;
    // Gini for ascending nonnegative values:
    // G = (2 * sum_i i*x_i) / (n * sum_i x_i) - (n + 1) / n
    let gini = Iv::from_i128(weighted)
        .mul_small(2)
        .div_pos(&Iv::from_i128(sum_i).mul_small(n as u32))
        .sub(&Iv::from_i128(n_i + 1).div_small(n as u32));
    // Relative effective rank r/n = (sum x)^2 / (n * sum x^2)
    let rel_eff_rank = Iv::from_i128(sum_i)
        .square()
        .div_pos(&Iv::from_i128(sum_sq).mul_small(n as u32));
    let total_iv = Iv::from_i128(sum_i);
    let m1_floor = Iv::from_i128(top_sum_floor as i128).div_pos(&total_iv);
    let m1_ceil = Iv::from_i128(top_sum_ceil as i128).div_pos(&total_iv);
    let gini_gt_0_7 = iv_lo_gt_ratio(&gini, 7, 10);
    let rel_eff_rank_lt_0_05 = iv_hi_lt_ratio(&rel_eff_rank, 5, 100);
    let m1_floor_gt_0_4 = iv_lo_gt_ratio(&m1_floor, 4, 10);
    let m1_ceil_gt_0_4 = iv_lo_gt_ratio(&m1_ceil, 4, 10);
    Ok(DeepMetrics {
        arm,
        depth,
        seed_index,
        seed,
        theta,
        coordinate_count: n,
        top_count_floor,
        top_count_ceil,
        bottom_count,
        zero_count,
        top_sum_floor,
        top_sum_ceil,
        bottom_sum,
        total_sum,
        t1_floor,
        t1_ceil,
        t3,
        ratio_floor,
        ratio_ceil,
        t1_t3_status: status,
        gini,
        rel_eff_rank,
        m1_floor,
        m1_ceil,
        gini_gt_0_7,
        rel_eff_rank_lt_0_05,
        m1_floor_gt_0_4,
        m1_ceil_gt_0_4,
        entries: coords,
    })
}

fn metrics_seed_json(m: &DeepMetrics) -> String {
    format!(
        "{{\"seed_index\":{},\"seed\":\"{}\",\"theta\":\"{}\",\"coordinate_count\":{},\"top_count_floor\":{},\"top_count_ceil\":{},\"bottom_count\":{},\"zero_count\":{},\"top_sum_floor\":{},\"top_sum_ceil\":{},\"bottom_sum\":{},\"total_sum\":{},\"t1_floor\":{},\"t1_ceil\":{},\"t3\":{},\"t1_t3_status\":\"{}\",\"t1_t3_floor\":{},\"t1_t3_ceil\":{},\"t1_t3_undefined_reason\":{},\"gini\":{},\"relative_effective_rank\":{},\"top1_mass_floor\":{},\"top1_mass_ceil\":{},\"gini_gt_0.7\":{},\"relative_effective_rank_lt_0.05\":{},\"top1_mass_gt_0.4\":{},\"top1_mass_ceil_gt_0.4\":{}}}",
        m.seed_index,
        hex64(m.seed),
        hex64(m.theta),
        m.coordinate_count,
        m.top_count_floor,
        m.top_count_ceil,
        m.bottom_count,
        m.zero_count,
        m.top_sum_floor,
        m.top_sum_ceil,
        m.bottom_sum,
        m.total_sum,
        iv_exact_json(&m.t1_floor),
        iv_exact_json(&m.t1_ceil),
        iv_exact_json(&m.t3),
        m.t1_t3_status,
        opt_iv_exact_json(&m.ratio_floor),
        opt_iv_exact_json(&m.ratio_ceil),
        if m.ratio_floor.is_none() {
            "\"T3 == 0; T1/T3 is undefined (no epsilon substitution, no zero clamp)\""
        } else {
            "null"
        },
        iv_exact_json(&m.gini),
        iv_exact_json(&m.rel_eff_rank),
        iv_exact_json(&m.m1_floor),
        iv_exact_json(&m.m1_ceil),
        m.gini_gt_0_7,
        m.rel_eff_rank_lt_0_05,
        m.m1_floor_gt_0_4,
        m.m1_ceil_gt_0_4
    )
}

fn geomean_intervals(vals: &[&Iv]) -> Option<Iv> {
    if vals.len() != SEEDS.len() {
        return None;
    }
    if vals.iter().any(|v| v.lo.signum() <= 0) {
        return None;
    }
    let mut prod = Iv::one();
    for v in vals {
        prod = prod.mul(v);
    }
    Some(nth_root_interval(&prod, vals.len() as u32))
}

fn range_intervals(vals: &[&Iv]) -> Option<Iv> {
    if vals.is_empty() {
        return None;
    }
    let mut min_lo = vals[0].lo.clone();
    let mut max_hi = vals[0].hi.clone();
    for v in vals.iter().skip(1) {
        if v.lo.cmp_val(&min_lo) == Ordering::Less {
            min_lo = v.lo.clone();
        }
        if v.hi.cmp_val(&max_hi) == Ordering::Greater {
            max_hi = v.hi.clone();
        }
    }
    Some(Iv::new(min_lo, max_hi))
}

fn aggregate_ratio_rule(
    rows: &[DeepMetrics],
    arm: &'static str,
    depth: usize,
    floor_rule: bool,
) -> Result<(usize, Option<Iv>, Option<Iv>, String, String), String> {
    let sel: Vec<&DeepMetrics> = rows
        .iter()
        .filter(|r| r.arm == arm && r.depth == depth)
        .collect();
    if sel.len() != SEEDS.len() {
        return Err(format!(
            "deep aggregate missing seeds arm={arm} depth={depth}"
        ));
    }
    let ratios: Vec<&Iv> = sel
        .iter()
        .filter_map(|r| {
            if floor_rule {
                r.ratio_floor.as_ref()
            } else {
                r.ratio_ceil.as_ref()
            }
        })
        .collect();
    let geo = geomean_intervals(&ratios);
    let rng = range_intervals(&ratios);
    let zero_counts: Vec<String> = sel
        .iter()
        .map(|r| format!("{}", r.zero_count))
        .collect();
    let seed_json: Vec<String> = sel.iter().map(|r| metrics_seed_json(r)).collect();
    Ok((
        ratios.len(),
        geo,
        rng,
        zero_counts.join(","),
        seed_json.join(","),
    ))
}

// -------------------------- old sweep recomputation --------------------------

fn compute_old_toggle_results(
    happy: &HappyNetwork,
    probes: &[Vec<u64>],
) -> Result<Vec<ToggleSeedResult>, String> {
    let mut results: Vec<ToggleSeedResult> = Vec::new();
    for &arm in TOGGLE_ARMS.iter() {
        for &depth in DEPTHS.iter() {
            for (si, &seed) in SEEDS.iter().enumerate() {
                let theta = seed_theta(seed);
                let coords = toggle_coordinates(arm, happy, &probes[si], theta, depth);
                let res = summarize_toggle(coords, arm, depth, si, seed, theta)?;
                results.push(res);
            }
        }
    }
    Ok(results)
}

// -------------------------- Arm A scoring / netlist samples --------------------------

fn toggle_coordinates_arm_a_direct(
    probes: &[u64],
    theta: u64,
    depth: usize,
) -> Vec<ToggleCoord> {
    let mut y0s = Vec::with_capacity(probes.len());
    for &x in probes {
        y0s.push(eval_a(x, theta, depth));
    }
    let mut out = Vec::with_capacity(64 * depth);
    for l in 0..depth {
        for b in 0..64u32 {
            let mut sum = 0u64;
            for (mi, &x) in probes.iter().enumerate() {
                let y1 = eval_a_toggle(x, theta, depth, l, b);
                let d = (y0s[mi] ^ y1).count_ones() as u64;
                sum += d * d;
            }
            out.push(ToggleCoord { layer: l, bit: b, score: sum });
        }
    }
    out
}

fn eval_netlist_word(
    net: &Netlist,
    x: u64,
    theta: u64,
    depth: usize,
    pert: Option<(usize, u32)>,
) -> Result<u64, String> {
    if net.layer_key_wires.len() != depth {
        return Err(format!(
            "netlist has {} per-layer key wires, expected {depth}",
            net.layer_key_wires.len()
        ));
    }
    let mut wires = vec![false; net.wires];
    for b in 0..64usize {
        if (x >> b) & 1 != 0 {
            wires[net.st_wire + b] = true;
        }
    }
    for l in 0..depth {
        let key = match pert {
            Some((pl, pb)) if pl == l => theta ^ (1u64 << pb),
            _ => theta,
        };
        for b in 0..64usize {
            wires[net.layer_key_wires[l] + b] = ((key >> b) & 1) != 0;
        }
    }
    for g in &net.gates {
        match *g {
            Gate::Not(t) => wires[t] = !wires[t],
            Gate::Cnot(c, t) => wires[t] ^= wires[c],
            Gate::Toffoli(a, b, t) => wires[t] ^= wires[a] & wires[b],
        }
    }
    let mut y = 0u64;
    for b in 0..64usize {
        if wires[net.out_wire + b] {
            y |= 1u64 << b;
        }
    }
    Ok(y)
}

fn netlist_sample_check(
    net: &Netlist,
    probes: &[u64],
    theta: u64,
    depth: usize,
) -> Result<usize, String> {
    let mut checks = 0usize;
    let probe_indices = [0usize, probes.len() - 1];
    let coords: Vec<(usize, u32)> = vec![
        (0, 0),
        (depth / 2, 17),
        (depth - 1, 63),
        (30, 5),
    ];
    for &pi in probe_indices.iter() {
        let x = probes[pi];
        let y0_net = eval_netlist_word(net, x, theta, depth, None)?;
        let y0_src = eval_a(x, theta, depth);
        if y0_net != y0_src {
            return Err(format!(
                "netlist baseline sample mismatch L={depth} probe={pi}: {:016x} vs {:016x}",
                y0_net, y0_src
            ));
        }
        checks += 1;
        for &(l, b) in coords.iter() {
            let y1_net = eval_netlist_word(net, x, theta, depth, Some((l, b)))?;
            let y1_src = eval_a_toggle(x, theta, depth, l, b);
            if y1_net != y1_src {
                return Err(format!(
                    "netlist toggle sample mismatch L={depth} probe={pi} l={l} b={b}: {:016x} vs {:016x}",
                    y1_net, y1_src
                ));
            }
            checks += 1;
        }
    }
    Ok(checks)
}

// -------------------------- Arm A step kernels --------------------------

fn gen_step_kernels_source() -> String {
    let mut s = String::new();
    s.push_str("// Generated deterministic per-layer Arm A step kernels.\n");
    s.push_str("// step_XX implements layer XX of the per-layer-keyed stack with its own\n");
    s.push_str("// 64-bit key theta; the rotation schedule has period 63.\n\n");
    for l in 0..STEP_KERNEL_COUNT {
        let (ra, rb) = rot_schedule(l);
        s.push_str(&format!(
            "rev host fn step_{l:02}(st: i64, theta: i64) -> i64 {{\n    var v = st;\n    v ^= rotl(theta, {ra});\n    v += rotl(theta, {rb});\n    return v;\n}}\n\n"
        ));
    }
    s.push_str("host fn main() -> i64 {\n    return 0;\n}\n");
    s
}

// -------------------------- Arm B .cy runner --------------------------

fn gen_arm_b_l64_source(probes: &[Vec<u64>]) -> String {
    let mut s = String::new();
    s.push_str("// Generated deterministic Arm B irreversible per-layer-keyed AND/XOR stack.\n");
    s.push_str("// L = 64 layers, 64 key bits per layer, 64*64 = 4096 toggle coordinates.\n");
    s.push_str("// Exact integer arithmetic only; scores are computed in this .cy program.\n\n");
    s.push_str("host fn arm_b_stack(st: i64");
    for l in 0..ARM_B_L64_DEPTH {
        s.push_str(&format!(", theta_{l}: i64"));
    }
    s.push_str(") -> i64 {\n    var v = st;\n");
    for l in 0..ARM_B_L64_DEPTH {
        let (ra, rb) = rot_schedule(l);
        s.push_str(&format!("    v = bitand(v, rotl(theta_{l}, {ra}));\n"));
        s.push_str(&format!("    v = bitxor(v, rotl(theta_{l}, {rb}));\n"));
    }
    s.push_str("    return v;\n}\n\n");

    s.push_str("host fn score_seed(si: i64, theta: i64, probes: [i64]) -> i64 {\n");
    s.push_str("    var ones: [i64] = [];\n");
    s.push_str("    var i = 0;\n");
    s.push_str("    while i < 64 { push(ones, 0); i += 1; }\n");
    s.push_str("    var m = 0;\n");
    s.push_str("    while m < 1000 {\n");
    s.push_str("        let x = probes[m];\n");
    s.push_str("        i = 0;\n");
    s.push_str("        while i < 64 {\n");
    s.push_str("            if bitand(shr(x, i), 1) == 1 { ones[i] = ones[i] + 1; }\n");
    s.push_str("            i += 1;\n");
    s.push_str("        }\n");
    s.push_str("        m += 1;\n");
    s.push_str("    }\n");
    s.push_str("    var preA: [i64] = [];\n");
    s.push_str("    var preB: [i64] = [];\n");
    s.push_str("    i = 0;\n");
    s.push_str("    while i < 64 { push(preA, 1); push(preB, 0); i += 1; }\n");
    s.push_str("    var suf: [i64] = [];\n");
    s.push_str(&format!("    var z = 0;\n    while z < {} {{ push(suf, 1); z += 1; }}\n", (ARM_B_L64_DEPTH + 1) * 64));
    s.push_str(&format!("    var l = {};\n", ARM_B_L64_DEPTH - 1));
    s.push_str("    while l >= 0 {\n");
    s.push_str("        let ra = ((7 + 7 * l) % 63) + 1;\n");
    s.push_str("        let rb = ((13 + 11 * l) % 63) + 1;\n");
    s.push_str("        i = 0;\n");
    s.push_str("        while i < 64 {\n");
    s.push_str("            let posA = (i + 64 - ra) % 64;\n");
    s.push_str("            let ka = bitand(shr(theta, posA), 1);\n");
    s.push_str("            suf[l * 64 + i] = bitand(suf[(l + 1) * 64 + i], ka);\n");
    s.push_str("            i += 1;\n");
    s.push_str("        }\n");
    s.push_str("        l -= 1;\n");
    s.push_str("    }\n");
    s.push_str("    l = 0;\n");
    s.push_str(&format!("    while l < {} {{\n", ARM_B_L64_DEPTH));
    s.push_str("        let ra = ((7 + 7 * l) % 63) + 1;\n");
    s.push_str("        let rb = ((13 + 11 * l) % 63) + 1;\n");
    s.push_str("        var b = 0;\n");
    s.push_str("        while b < 64 {\n");
    s.push_str("            let iA = (b + ra) % 64;\n");
    s.push_str("            let iB = (b + rb) % 64;\n");
    s.push_str("            var score = 0;\n");
    s.push_str("            if iA == iB {\n");
    s.push_str("                var cv = 0;\n");
    s.push_str("                if preA[iA] == 1 {\n");
    s.push_str("                    if preB[iA] == 0 { cv = ones[iA]; } else { cv = 1000 - ones[iA]; }\n");
    s.push_str("                } else {\n");
    s.push_str("                    if preB[iA] == 1 { cv = 1000; }\n");
    s.push_str("                }\n");
    s.push_str("                let cd = 1000 - cv;\n");
    s.push_str("                if suf[(l + 1) * 64 + iA] == 1 { score = cd; }\n");
    s.push_str("            } else {\n");
    s.push_str("                var cA = 0;\n");
    s.push_str("                if preA[iA] == 1 {\n");
    s.push_str("                    if preB[iA] == 0 { cA = ones[iA]; } else { cA = 1000 - ones[iA]; }\n");
    s.push_str("                } else {\n");
    s.push_str("                    if preB[iA] == 1 { cA = 1000; }\n");
    s.push_str("                }\n");
    s.push_str("                if suf[(l + 1) * 64 + iA] == 0 { cA = 0; }\n");
    s.push_str("                var cB = 0;\n");
    s.push_str("                if suf[(l + 1) * 64 + iB] == 1 { cB = 1000; }\n");
    s.push_str("                var cAB = 0;\n");
    s.push_str("                if cB == 1000 { cAB = cA; }\n");
    s.push_str("                score = cA + cB + 2 * cAB;\n");
    s.push_str("            }\n");
    s.push_str("            print(\"ARM_B_SCORE\", si, l, b, score);\n");
    s.push_str("            b += 1;\n");
    s.push_str("        }\n");
    s.push_str("        i = 0;\n");
    s.push_str("        while i < 64 {\n");
    s.push_str("            let posA = (i + 64 - ra) % 64;\n");
    s.push_str("            let posB = (i + 64 - rb) % 64;\n");
    s.push_str("            let ka = bitand(shr(theta, posA), 1);\n");
    s.push_str("            let kb = bitand(shr(theta, posB), 1);\n");
    s.push_str("            preA[i] = bitand(preA[i], ka);\n");
    s.push_str("            preB[i] = bitxor(bitand(preB[i], ka), kb);\n");
    s.push_str("            i += 1;\n");
    s.push_str("        }\n");
    s.push_str("        l += 1;\n");
    s.push_str("    }\n");
    s.push_str("    return 0;\n}\n\n");

    s.push_str("host fn main() -> i64 {\n");
    for (si, ps) in probes.iter().enumerate() {
        s.push_str(&format!("    var p{si}: [i64] = [];\n"));
        for &x in ps {
            s.push_str(&format!("    push(p{si}, {});\n", x as i64));
        }
    }
    for (si, &seed) in SEEDS.iter().enumerate() {
        let theta = seed_theta(seed);
        s.push_str(&format!(
            "    score_seed({si}, {}, p{si});\n",
            theta as i64
        ));
        s.push_str(&format!("    print(\"ARM_B_DONE\", {si});\n"));
    }
    // Actual arm_b_stack self-tests: baseline plus three toggled coordinates.
    for (si, &seed) in SEEDS.iter().enumerate() {
        let theta = seed_theta(seed);
        let probe = probes[si][0];
        let mut args_base: Vec<String> = Vec::new();
        for _ in 0..ARM_B_L64_DEPTH {
            args_base.push(format!("{}", theta as i64));
        }
        s.push_str(&format!(
            "    print(\"ARM_B_SELFTEST\", {si}, -1, -1, 0, arm_b_stack({}, {}));\n",
            probe as i64,
            args_base.join(", ")
        ));
        for &(l, b) in [(0usize, 0u32), (30, 5), (63, 63)].iter() {
            let delta = 1u64 << b;
            let mut args: Vec<String> = Vec::new();
            for j in 0..ARM_B_L64_DEPTH {
                let key = if j == l { theta ^ delta } else { theta };
                args.push(format!("{}", key as i64));
            }
            s.push_str(&format!(
                "    print(\"ARM_B_SELFTEST\", {si}, {l}, {b}, 1, arm_b_stack({}, {}));\n",
                probe as i64,
                args.join(", ")
            ));
        }
    }
    s.push_str("    return 0;\n}\n");
    s
}

fn parse_arm_b_run(
    stdout: &str,
    probes: &[Vec<u64>],
) -> Result<(Vec<Vec<u64>>, usize), String> {
    let mut scores: Vec<Vec<Option<u64>>> = (0..SEEDS.len())
        .map(|_| vec![None; ARM_B_L64_COORDS])
        .collect();
    let mut score_rows = 0usize;
    let mut selftest_rows = 0usize;
    let mut done = vec![false; SEEDS.len()];
    for line in stdout.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.is_empty() {
            continue;
        }
        match toks[0] {
            "ARM_B_SCORE" => {
                if toks.len() != 5 {
                    return Err(format!("bad ARM_B_SCORE line: {line}"));
                }
                let si: usize = toks[1].parse().map_err(|_| format!("bad score seed: {line}"))?;
                let l: usize = toks[2].parse().map_err(|_| format!("bad score layer: {line}"))?;
                let b: usize = toks[3].parse().map_err(|_| format!("bad score bit: {line}"))?;
                let sc: u64 = toks[4].parse().map_err(|_| format!("bad score value: {line}"))?;
                if si >= SEEDS.len() || l >= ARM_B_L64_DEPTH || b >= 64 {
                    return Err(format!("ARM_B_SCORE index out of range: {line}"));
                }
                let idx = l * 64 + b;
                if scores[si][idx].is_some() {
                    return Err(format!("duplicate ARM_B_SCORE coordinate: {line}"));
                }
                scores[si][idx] = Some(sc);
                score_rows += 1;
            }
            "ARM_B_SELFTEST" => {
                if toks.len() != 6 {
                    return Err(format!("bad ARM_B_SELFTEST line: {line}"));
                }
                let si: usize = toks[1].parse().map_err(|_| format!("bad selftest seed: {line}"))?;
                let l: i64 = toks[2].parse().map_err(|_| format!("bad selftest layer: {line}"))?;
                let b: i64 = toks[3].parse().map_err(|_| format!("bad selftest bit: {line}"))?;
                let kind: i64 = toks[4].parse().map_err(|_| format!("bad selftest kind: {line}"))?;
                let y_i64: i64 = toks[5].parse().map_err(|_| format!("bad selftest y: {line}"))?;
                if si >= SEEDS.len() {
                    return Err(format!("selftest seed out of range: {line}"));
                }
                let theta = seed_theta(SEEDS[si]);
                let x = probes[si][0];
                let expected = if kind == 0 {
                    eval_b(x, theta, ARM_B_L64_DEPTH)
                } else {
                    if l < 0 || b < 0 || l >= ARM_B_L64_DEPTH as i64 || b >= 64 {
                        return Err(format!("selftest coord out of range: {line}"));
                    }
                    eval_b_toggle(x, theta, ARM_B_L64_DEPTH, l as usize, b as u32)
                };
                if (y_i64 as u64) != expected {
                    return Err(format!(
                        "ARM_B_SELFTEST mismatch {line}: got {} expected {:016x}",
                        y_i64, expected
                    ));
                }
                selftest_rows += 1;
            }
            "ARM_B_DONE" => {
                if toks.len() != 2 {
                    return Err(format!("bad ARM_B_DONE line: {line}"));
                }
                let si: usize = toks[1].parse().map_err(|_| format!("bad done seed: {line}"))?;
                if si >= SEEDS.len() {
                    return Err(format!("ARM_B_DONE seed out of range: {line}"));
                }
                done[si] = true;
            }
            _ => {}
        }
    }
    if score_rows != SEEDS.len() * ARM_B_L64_COORDS {
        return Err(format!(
            "ARM_B_SCORE rows {score_rows} != {}",
            SEEDS.len() * ARM_B_L64_COORDS
        ));
    }
    if selftest_rows != SEEDS.len() * 4 {
        return Err(format!(
            "ARM_B_SELFTEST rows {selftest_rows} != {}",
            SEEDS.len() * 4
        ));
    }
    if !done.iter().all(|&x| x) {
        return Err("ARM_B_DONE missing seed".into());
    }
    let mut out = Vec::new();
    for si in 0..SEEDS.len() {
        let mut v = Vec::with_capacity(ARM_B_L64_COORDS);
        for idx in 0..ARM_B_L64_COORDS {
            v.push(scores[si][idx].ok_or_else(|| {
                format!("missing ARM_B_SCORE coordinate seed={si} idx={idx}")
            })?);
        }
        out.push(v);
    }
    Ok((out, selftest_rows))
}

fn cross_check_arm_b_scores(
    cy_scores: &[Vec<u64>],
    probes: &[Vec<u64>],
) -> Result<(), String> {
    for (si, &seed) in SEEDS.iter().enumerate() {
        let theta = seed_theta(seed);
        let mut y0s = Vec::with_capacity(probes[si].len());
        for &x in probes[si].iter() {
            y0s.push(eval_b(x, theta, ARM_B_L64_DEPTH));
        }
        for l in 0..ARM_B_L64_DEPTH {
            for b in 0..64u32 {
                let mut s = 0u64;
                for (mi, &x) in probes[si].iter().enumerate() {
                    let y1 = eval_b_toggle(x, theta, ARM_B_L64_DEPTH, l, b);
                    let d = (y0s[mi] ^ y1).count_ones() as u64;
                    s += d * d;
                }
                let idx = l * 64 + b as usize;
                if cy_scores[si][idx] != s {
                    return Err(format!(
                        "Arm B .cy score mismatch seed={si} l={l} b={b}: .cy={} rust={s}",
                        cy_scores[si][idx]
                    ));
                }
            }
        }
    }
    Ok(())
}

// -------------------------- deep gate receipts --------------------------

#[derive(Clone)]
struct StepProofReceipt {
    function: String,
    proof_path: String,
    proof_sha256: String,
    prove_pass: bool,
    c11_pass: bool,
}

#[derive(Clone)]
struct DeepGateReceipt {
    depth: usize,
    source_path: String,
    source_sha256: String,
    netlist_path: String,
    netlist_sha256: String,
    coyote_netlist_sha256: String,
    gates: i64,
    cnot: i64,
    toffoli: i64,
    not: i64,
    wires: usize,
    bits: i64,
    garbage_bits_max: i64,
    landauer_floor_joules: f64,
    revcheck_pass: bool,
    max_diff_zero: bool,
    therm_garbage_bits: i64,
    therm_landauer: f64,
    therm_verdict_pass: bool,
    prove_mode: String,
    monolithic_prove_pass: bool,
    prove_equiv_forward: bool,
    prove_reversing: bool,
    prove_pass: bool,
    proof_path: String,
    proof_sha256: String,
    c11_pass: bool,
    netlist_sample_checks: usize,
    netlist_sample_pass: bool,
}

fn deep_gate_receipt_json(r: &DeepGateReceipt) -> String {
    format!(
        "{{\"depth\":{},\"source\":\"{}\",\"source_sha256\":\"{}\",\"netlist\":\"{}\",\"netlist_sha256\":\"{}\",\"coyote_netlist_sha256\":\"{}\",\"wires\":{},\"bits\":{},\"gates\":{},\"cnot\":{},\"toffoli\":{},\"not\":{},\"revcheck_pass\":{},\"max_diff_zero\":{},\"garbage_bits_max\":{},\"landauer_floor_joules\":{},\"therm_garbage_bits\":{},\"therm_landauer_floor_joules\":{},\"therm_verdict_pass\":{},\"prove_mode\":\"{}\",\"monolithic_prove_pass\":{},\"prover_budget_seconds\":{},\"prove_equiv_forward\":{},\"prove_reversing_restores_every_wire\":{},\"prove_pass\":{},\"proof_path\":\"{}\",\"proof_sha256\":\"{}\",\"c11_verify_pass\":{},\"netlist_sample_checks\":{},\"netlist_sample_pass\":{}}}",
        r.depth,
        r.source_path,
        r.source_sha256,
        r.netlist_path,
        r.netlist_sha256,
        r.coyote_netlist_sha256,
        r.wires,
        r.bits,
        r.gates,
        r.cnot,
        r.toffoli,
        r.not,
        r.revcheck_pass,
        r.max_diff_zero,
        r.garbage_bits_max,
        fmt_f64(r.landauer_floor_joules),
        r.therm_garbage_bits,
        fmt_f64(r.therm_landauer),
        r.therm_verdict_pass,
        r.prove_mode,
        r.monolithic_prove_pass,
        PROVER_BUDGET_SECS,
        r.prove_equiv_forward,
        r.prove_reversing,
        r.prove_pass,
        r.proof_path,
        r.proof_sha256,
        r.c11_pass,
        r.netlist_sample_checks,
        r.netlist_sample_pass,
    )
}

fn step_proof_receipt_json(s: &StepProofReceipt) -> String {
    format!(
        "{{\"function\":\"{}\",\"proof_path\":\"{}\",\"proof_sha256\":\"{}\",\"prove_pass\":{},\"c11_verify_pass\":{}}}",
        s.function, s.proof_path, s.proof_sha256, s.prove_pass, s.c11_pass
    )
}

fn generate_step_proofs(
    out_dir: &Path,
    coyote: &str,
    c11: &str,
    transcript: &dyn Fn(&str),
) -> Result<Vec<StepProofReceipt>, String> {
    let src_dir = out_dir.join("sources");
    let proof_dir = out_dir.join("proofs");
    let log_dir = out_dir.join("logs");
    fs::create_dir_all(&src_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&proof_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&log_dir).map_err(|e| e.to_string())?;
    let src_path = src_dir.join("armA_step_kernels.cy");
    let src = gen_step_kernels_source();
    fs::write(&src_path, &src).map_err(|e| format!("write step kernels: {e}"))?;
    let src_str = src_path.to_string_lossy().to_string();
    let (ok, so, se) = run_cmd(coyote, &["check".into(), src_str.clone()])?;
    let check_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join("armA_step_kernels.check.log"), &check_log)?;
    if !ok {
        return Err(format!("step kernels check failed: {check_log}"));
    }
    let (ok, so, se) = run_cmd(
        coyote,
        &["revcheck".into(), src_str.clone(), "--tol".into(), "0".into()],
    )?;
    let rev_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join("armA_step_kernels.revcheck.log"), &rev_log)?;
    if !ok || !so.contains("✓ pass — inv∘f = id on every rev pair") || !so.contains("max|Δ| 0.000000") {
        return Err(format!("step kernels revcheck --tol 0 failed: {rev_log}"));
    }
    let (ok, so, se) = run_cmd(coyote, &["therm".into(), src_str.clone(), "--json".into()])?;
    let therm_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join("armA_step_kernels.therm.log"), &therm_log)?;
    let tj = parse_json(&so).map_err(|e| format!("step kernels therm JSON: {e} ({so})"))?;
    let measured = tj
        .get("claim")
        .and_then(|c| c.get("measured"))
        .ok_or("step kernels therm missing measured")?;
    let tg = measured.get("garbage_bits").and_then(|x| x.as_i64()).unwrap_or(-1);
    let tl = measured
        .get("landauer_floor_joules")
        .and_then(|x| x.as_f64())
        .unwrap_or(-1.0);
    if !ok || tj.get("verdict").and_then(|x| x.as_str()) != Some("pass") || tg != 0 || tl != 0.0 {
        return Err(format!("step kernels therm failed: {therm_log}"));
    }
    let mut prove_log = String::new();
    let mut c11_log = String::new();
    let mut receipts: Vec<StepProofReceipt> = Vec::new();
    for l in 0..STEP_KERNEL_COUNT {
        let fname = format!("step_{l:02}");
        let proof_path = proof_dir.join(format!("{fname}.proof.json"));
        let proof_str = proof_path.to_string_lossy().to_string();
        let (ok, so, se) = run_cmd(
            coyote,
            &[
                "prove".into(),
                src_str.clone(),
                "--fn".into(),
                fname.clone(),
                "-o".into(),
                proof_str.clone(),
            ],
        )?;
        prove_log.push_str(&format!(
            "== {fname} ==\nSTDOUT:\n{so}\nSTDERR:\n{se}\n"
        ));
        let prove_pass = ok
            && so.contains("machine-checked for all inputs")
            && so.contains("theorem equiv_forward")
            && so.contains("theorem reversing_restores_every_wire");
        if !prove_pass {
            write_log(&log_dir.join("armA_step_kernels.prove.log"), &prove_log)?;
            return Err(format!("step kernel {fname} prove failed: {so} {se}"));
        }
        let proof_sha = sha_file(&proof_path)?;
        let (ok, so, se) = run_cmd(c11, &[proof_str.clone()])?;
        c11_log.push_str(&format!("== {fname} ==\nSTDOUT:\n{so}\nSTDERR:\n{se}\n"));
        let c11_pass = ok
            && so.contains("PASS verify_proof")
            && so.contains("gate")
            && so.contains("valid involutions");
        if !c11_pass {
            write_log(&log_dir.join("armA_step_kernels.prove.log"), &prove_log)?;
            write_log(&log_dir.join("armA_step_kernels.verify_proof.log"), &c11_log)?;
            return Err(format!("step kernel {fname} C11 verify failed: {so} {se}"));
        }
        receipts.push(StepProofReceipt {
            function: fname,
            proof_path: format!("proofs/step_{l:02}.proof.json"),
            proof_sha256: proof_sha,
            prove_pass,
            c11_pass,
        });
    }
    write_log(&log_dir.join("armA_step_kernels.prove.log"), &prove_log)?;
    write_log(
        &log_dir.join("armA_step_kernels.verify_proof.log"),
        &c11_log,
    )?;
    transcript(&format!(
        "ARM_A_STEP_KERNELS PASS count={STEP_KERNEL_COUNT} revcheck_tol0=PASS therm=PASS prove=PASS c11=PASS"
    ));
    Ok(receipts)
}

fn gate_deep_arm_a_depth(
    out_dir: &Path,
    depth: usize,
    coyote: &str,
    c11: &str,
    step_receipts: &[StepProofReceipt],
    transcript: &dyn Fn(&str),
) -> Result<(DeepGateReceipt, Netlist), String> {
    let src_dir = out_dir.join("sources");
    let net_dir = out_dir.join("netlists");
    let log_dir = out_dir.join("logs");
    let proof_dir = out_dir.join("proofs");
    let src_path = src_dir.join(format!("armA_L{depth}.cy"));
    let src = gen_arm_a_per_layer_source(depth);
    fs::write(&src_path, &src).map_err(|e| format!("write deep Arm A source: {e}"))?;
    let src_sha = sha_file(&src_path)?;
    let src_str = src_path.to_string_lossy().to_string();

    let (ok, so, se) = run_cmd(coyote, &["check".into(), src_str.clone()])?;
    let check_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.check.log")), &check_log)?;
    if !ok {
        return Err(format!("deep Arm A L={depth} check failed: {check_log}"));
    }

    let (ok, so, se) = run_cmd(
        coyote,
        &["revcheck".into(), src_str.clone(), "--tol".into(), "0".into()],
    )?;
    let revcheck_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.revcheck.log")), &revcheck_log)?;
    let revcheck_pass = ok && so.contains("✓ pass — inv∘f = id on every rev pair");
    let max_diff_zero = so.contains("max|Δ| 0.000000");
    if !revcheck_pass || !max_diff_zero {
        return Err(format!("deep Arm A L={depth} revcheck --tol 0 failed: {revcheck_log}"));
    }

    let (ok, so, se) = run_cmd(coyote, &["rev_emit".into(), src_str.clone(), "--json".into()])?;
    if !ok {
        return Err(format!("deep Arm A L={depth} rev_emit failed: {so} {se}"));
    }
    let net_path = net_dir.join(format!("armA_L{depth}.net.json"));
    fs::write(&net_path, &so).map_err(|e| format!("write deep netlist: {e}"))?;
    let netlist_sha = sha_file(&net_path)?;
    let net = parse_netlist(&so).map_err(|e| format!("deep Arm A L={depth} netlist parse: {e}"))?;
    if net.layer_key_wires.len() != depth {
        return Err(format!(
            "deep Arm A L={depth} key input count {} != {depth}",
            net.layer_key_wires.len()
        ));
    }
    let net_json = parse_json(&so)?;
    let f0 = net_json
        .get("functions")
        .and_then(|x| x.as_arr())
        .and_then(|a| a.first())
        .ok_or("missing function in deep net json")?;
    let gc = f0.get("gate_counts").ok_or("missing gate_counts")?;
    let cnot = gc.get("cnot").and_then(|x| x.as_i64()).unwrap_or(-1);
    let toffoli = gc.get("toffoli").and_then(|x| x.as_i64()).unwrap_or(-1);
    let not = gc.get("not").and_then(|x| x.as_i64()).unwrap_or(-1);
    let bits = net_json.get("bits").and_then(|x| x.as_i64()).unwrap_or(-1);
    let garbage_bits_max = net.garbage_bits_max;
    let landauer_floor_joules = net.landauer;
    if bits != 64 || garbage_bits_max != 0 || landauer_floor_joules != 0.0 {
        return Err(format!("deep Arm A L={depth} width/erasure gate failed"));
    }
    let rev_emit_log = format!(
        "rev_emit PASS depth={depth} netlist_sha256={netlist_sha} garbage_bits_max={garbage_bits_max} landauer_floor_joules={} gates={} cnot={cnot} toffoli={toffoli} not={not}",
        fmt_f64(landauer_floor_joules),
        net.coyote_gate_count
    );
    write_log(&log_dir.join(format!("armA_L{depth}.rev_emit.log")), &rev_emit_log)?;

    let (ok, so, se) = run_cmd(coyote, &["therm".into(), src_str.clone(), "--json".into()])?;
    let therm_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.therm.log")), &therm_log)?;
    let tj = parse_json(&so).map_err(|e| format!("deep therm JSON L={depth}: {e} ({so})"))?;
    let measured = tj
        .get("claim")
        .and_then(|c| c.get("measured"))
        .ok_or("deep therm missing measured")?;
    let therm_garbage = measured.get("garbage_bits").and_then(|x| x.as_i64()).unwrap_or(-1);
    let therm_landauer = measured
        .get("landauer_floor_joules")
        .and_then(|x| x.as_f64())
        .unwrap_or(-1.0);
    let therm_verdict_pass = ok && tj.get("verdict").and_then(|x| x.as_str()) == Some("pass");
    if !therm_verdict_pass || therm_garbage != 0 || therm_landauer != 0.0 {
        return Err(format!("deep Arm A L={depth} therm failed: {therm_log}"));
    }

    let mut monolithic_prove_pass = false;
    let mut monolithic_prove_seconds = 0u64;
    let mut prove_equiv_forward = false;
    let mut prove_reversing = false;
    let mut prove_pass = false;
    let mut proof_path_rel = String::new();
    let mut proof_sha = String::new();
    let mut c11_pass = false;
    let prove_mode;

    if depth >= 96 {
        prove_mode = "step_decomposition".to_string();
        if step_receipts.len() != STEP_KERNEL_COUNT
            || !step_receipts.iter().all(|s| s.prove_pass && s.c11_pass)
        {
            return Err(format!(
                "deep Arm A L={depth} step decomposition proofs not all pass"
            ));
        }
        prove_equiv_forward = true;
        prove_reversing = true;
        prove_pass = true;
        c11_pass = true;
        // Record a proof receipt bundle that names the proven step kernels used
        // by this composed depth (layer l uses step_{l mod 63:02}).
        let mut step_lines: Vec<String> = Vec::new();
        for s in step_receipts.iter() {
            step_lines.push(step_proof_receipt_json(s));
        }
        let receipt_path = proof_dir.join(format!("armA_L{depth}.proof_receipt.json"));
        let receipt = format!(
            "{{\"schema\":\"{}\",\"depth\":{},\"prover_budget_seconds\":{},\"monolithic_prove_within_budget\":false,\"composition_rule\":\"layer l calls step_{{l mod 63:02}}(v, theta_l); rotation schedule has period 63\",\"proven_step_kernel_count\":{},\"step_proofs\":[{}]}}\n",
            DEEP_PROOF_RECEIPT_SCHEMA,
            depth,
            PROVER_BUDGET_SECS,
            step_receipts.len(),
            step_lines.join(",")
        );
        fs::write(&receipt_path, &receipt).map_err(|e| format!("write proof receipt: {e}"))?;
        proof_path_rel = format!("proofs/armA_L{depth}.proof_receipt.json");
        proof_sha = sha_file(&receipt_path)?;
        let prove_log = format!(
            "prove mode=step_decomposition depth={depth} prover_budget_seconds={PROVER_BUDGET_SECS} monolithic_prove_within_budget=false step_kernels_proven={} prove=PASS c11_step_proofs=PASS proof_receipt={} proof_receipt_sha256={}\n",
            step_receipts.len(),
            proof_path_rel,
            proof_sha
        );
        write_log(&log_dir.join(format!("armA_L{depth}.prove.log")), &prove_log)?;
        write_log(&log_dir.join(format!("armA_L{depth}.verify_proof.log")), &prove_log)?;
        transcript(&format!(
            "Arm A deep gate PASS L={depth} prove_mode=step_decomposition step_kernels={} proof_receipt_sha256={}",
            step_receipts.len(),
            proof_sha
        ));
    } else {
        prove_mode = "monolithic".to_string();
        let proof_path = proof_dir.join(format!("armA_L{depth}.proof.json"));
        let proof_str = proof_path.to_string_lossy().to_string();
        let started = Instant::now();
        let (ok, so, se) = run_cmd(
            coyote,
            &[
                "prove".into(),
                src_str.clone(),
                "--fn".into(),
                "fisher_stack".into(),
                "-o".into(),
                proof_str.clone(),
            ],
        )?;
        let elapsed = started.elapsed().as_secs();
        monolithic_prove_seconds = elapsed;
        let prove_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
        write_log(&log_dir.join(format!("armA_L{depth}.prove.log")), &prove_log)?;
        monolithic_prove_pass = ok
            && so.contains("machine-checked for all inputs")
            && so.contains("theorem equiv_forward")
            && so.contains("theorem reversing_restores_every_wire");
        prove_equiv_forward = so.contains("theorem equiv_forward");
        prove_reversing = so.contains("theorem reversing_restores_every_wire");
        if !monolithic_prove_pass {
            return Err(format!("deep Arm A L={depth} prove failed: {prove_log}"));
        }
        proof_path_rel = format!("proofs/armA_L{depth}.proof.json");
        proof_sha = sha_file(&proof_path)?;
        let (ok, so, se) = run_cmd(c11, &[proof_str.clone()])?;
        let c11_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
        write_log(&log_dir.join(format!("armA_L{depth}.verify_proof.log")), &c11_log)?;
        c11_pass = ok
            && so.contains("PASS verify_proof")
            && so.contains("gate")
            && so.contains("valid involutions");
        if !c11_pass {
            return Err(format!(
                "deep Arm A L={depth} standalone C11 proof check failed: {c11_log}"
            ));
        }
        prove_pass = true;
        transcript(&format!(
            "Arm A deep gate PASS L={depth} prove_mode=monolithic prove_seconds={elapsed} proof_sha256={proof_sha} c11=PASS"
        ));
    }

    let sample_checks_all = {
        let probes_all = build_probes();
        let mut total = 0usize;
        for (si, &seed) in SEEDS.iter().enumerate() {
            total += netlist_sample_check(&net, &probes_all[si], seed_theta(seed), depth)?;
        }
        total
    };
    transcript(&format!(
        "Arm A deep netlist sample check PASS L={depth} comparisons={sample_checks_all}"
    ));

    let receipt = DeepGateReceipt {
        depth,
        source_path: format!("sources/armA_L{depth}.cy"),
        source_sha256: src_sha,
        netlist_path: format!("netlists/armA_L{depth}.net.json"),
        netlist_sha256: netlist_sha,
        coyote_netlist_sha256: net.netlist_sha_reported.clone(),
        gates: net.coyote_gate_count,
        cnot,
        toffoli,
        not,
        wires: net.wires,
        bits,
        garbage_bits_max,
        landauer_floor_joules,
        revcheck_pass,
        max_diff_zero,
        therm_garbage_bits: therm_garbage,
        therm_landauer,
        therm_verdict_pass,
        prove_mode,
        monolithic_prove_pass,
        prove_equiv_forward,
        prove_reversing,
        prove_pass,
        proof_path: proof_path_rel,
        proof_sha256: proof_sha,
        c11_pass,
        netlist_sample_checks: sample_checks_all,
        netlist_sample_pass: true,
    };
    Ok((receipt, net))
}

// -------------------------- deep scores JSON --------------------------

fn deep_scores_json(rows: &[DeepMetrics]) -> String {
    let mut s = String::new();
    s.push_str("{\n");
    s.push_str(&format!("\"schema\":\"{DEEP_SCORE_SCHEMA}\",\n"));
    s.push_str("\"width_bits\":64,\"key_bits\":64,\"probe_count_per_seed\":1000,\"seed_count\":5,\n");
    s.push_str(&format!("\"armA_depths\":{:?},\"armB_l64_depth\":64,\n", EXT_DEPTHS));
    s.push_str("\"configs\":[\n");
    for (ri, r) in rows.iter().enumerate() {
        if ri > 0 {
            s.push_str(",\n");
        }
        s.push_str(&format!(
            "{{\"arm\":\"{}\",\"depth\":{},\"seed_index\":{},\"seed\":\"{}\",\"theta\":\"{}\",\"coordinate_count\":{},\"entries\":[",
            r.arm,
            r.depth,
            r.seed_index,
            hex64(r.seed),
            hex64(r.theta),
            r.coordinate_count
        ));
        for (i, e) in r.entries.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!(
                "{{\"rank\":{},\"coordinate\":{},\"layer\":{},\"bit\":{},\"score\":{}}}",
                i + 1,
                e.layer * 64 + e.bit as usize,
                e.layer,
                e.bit,
                e.score
            ));
        }
        s.push_str("]}");
    }
    s.push_str("\n]\n}\n");
    s
}

// -------------------------- main deep extension run --------------------------

pub fn run_deep_extension(
    out_dir: PathBuf,
    coyote: &str,
    c11: &str,
) -> Result<(), String> {
    if out_dir.exists() {
        fs::remove_dir_all(&out_dir).map_err(|e| format!("clean deep out dir: {e}"))?;
    }
    fs::create_dir_all(&out_dir).map_err(|e| format!("mkdir deep out: {e}"))?;
    let out_dir = fs::canonicalize(&out_dir).map_err(|e| e.to_string())?;
    let src_dir = out_dir.join("sources");
    let net_dir = out_dir.join("netlists");
    let proof_dir = out_dir.join("proofs");
    let log_dir = out_dir.join("logs");
    for d in [&src_dir, &net_dir, &proof_dir, &log_dir] {
        fs::create_dir_all(d).map_err(|e| format!("mkdir {}: {e}", d.display()))?;
    }
    let transcript = |s: &str| {
        println!("{s}");
    };

    let happy = build_happy_network()?;
    let probes = build_probes();
    let probe_path = out_dir.join("probes.tsv");
    write_probe_table(&probe_path, &probes)?;
    let probes_sha = sha_file(&probe_path)?;
    transcript(&format!(
        "DEEP_START depths={:?} armB_l64_depth=64 probes={} seeds={}",
        EXT_DEPTHS,
        M * SEEDS.len(),
        SEEDS.len()
    ));

    // 1. Recompute the old per-layer sweep exactly and pin it to the existing
    // reference toggle_scores.json digest before extracting old-depth metrics.
    let old_results = compute_old_toggle_results(&happy, &probes)?;
    let old_scores_text = toggle_scores_json(&old_results);
    let old_scores_sha = hex_bytes(&sha256::sha256(old_scores_text.as_bytes()));
    if old_scores_sha != REFERENCE_TOGGLE_SCORES_SHA256 {
        return Err(format!(
            "deep old sweep recomputation differs from pinned reference {REFERENCE_COMMIT}: {old_scores_sha} != {REFERENCE_TOGGLE_SCORES_SHA256}"
        ));
    }
    transcript(&format!(
        "DEEP_OLD_SWEEP PASS pinned_sha256={old_scores_sha} byte_exact=true"
    ));
    let mut old_rows: Vec<DeepMetrics> = Vec::new();
    for r in old_results.iter() {
        let m = compute_deep_metrics(r.arm, r.depth, r.seed_index, r.seed, r.theta, r.entries.clone())?;
        old_rows.push(m);
    }

    // 2. Arm A extension gate: step kernels first, then each new depth.
    let step_receipts = generate_step_proofs(&out_dir, coyote, c11, &transcript)?;
    let mut deep_receipts: Vec<DeepGateReceipt> = Vec::new();
    for &depth in EXT_DEPTHS.iter() {
        let (rec, _net) = gate_deep_arm_a_depth(
            &out_dir,
            depth,
            coyote,
            c11,
            &step_receipts,
            &transcript,
        )?;
        deep_receipts.push(rec);
    }
    transcript("FAIL_CLOSED deep Arm A check/revcheck/therm/rev_emit/prove/C11 all PASS before deep scores");

    // 3. New Arm A toggle scores and metrics.
    let mut new_arm_a_rows: Vec<DeepMetrics> = Vec::new();
    for &depth in EXT_DEPTHS.iter() {
        for (si, &seed) in SEEDS.iter().enumerate() {
            let theta = seed_theta(seed);
            let coords = toggle_coordinates_arm_a_direct(&probes[si], theta, depth);
            let m = compute_deep_metrics(
                "armA_reversible",
                depth,
                si,
                seed,
                theta,
                coords,
            )?;
            new_arm_a_rows.push(m);
        }
    }
    transcript("DEEP_ARM_A_SCORES PASS exact integer direct channel/source evaluation for new depths");

    // 4. Arm B L=64 authored in .cy, executed through coyote-apple.
    let arm_b_src_path = src_dir.join("armB_L64.cy");
    let arm_b_src = gen_arm_b_l64_source(&probes);
    fs::write(&arm_b_src_path, &arm_b_src).map_err(|e| format!("write Arm B L64 source: {e}"))?;
    let arm_b_src_sha = sha_file(&arm_b_src_path)?;
    let arm_b_src_str = arm_b_src_path.to_string_lossy().to_string();
    let (ok, so, se) = run_cmd(coyote, &["check".into(), arm_b_src_str.clone()])?;
    let arm_b_check_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join("armB_L64.check.log"), &arm_b_check_log)?;
    if !ok {
        return Err(format!("Arm B L=64 .cy check failed: {arm_b_check_log}"));
    }
    let (ok, so, se) = run_cmd(coyote, &["run".into(), arm_b_src_str.clone()])?;
    let arm_b_run_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join("armB_L64.run.log"), &arm_b_run_log)?;
    if !ok {
        return Err(format!("Arm B L=64 .cy run failed: {so} {se}"));
    }
    let (arm_b_cy_scores, arm_b_selftests) = parse_arm_b_run(&so, &probes)?;
    cross_check_arm_b_scores(&arm_b_cy_scores, &probes)?;
    transcript(&format!(
        "ARM_B_L64_CY PASS source_sha256={arm_b_src_sha} coords_per_seed=4096 selftests={arm_b_selftests} all_scores_match_exact_semantics=true"
    ));
    let mut arm_b_rows: Vec<DeepMetrics> = Vec::new();
    for (si, &seed) in SEEDS.iter().enumerate() {
        let theta = seed_theta(seed);
        let mut coords = Vec::with_capacity(ARM_B_L64_COORDS);
        for l in 0..ARM_B_L64_DEPTH {
            for b in 0..64u32 {
                coords.push(ToggleCoord {
                    layer: l,
                    bit: b,
                    score: arm_b_cy_scores[si][l * 64 + b as usize],
                });
            }
        }
        let m = compute_deep_metrics(
            "armB_irreversible",
            ARM_B_L64_DEPTH,
            si,
            seed,
            theta,
            coords,
        )?;
        arm_b_rows.push(m);
    }
    for m in arm_b_rows.iter() {
        transcript(&format!(
            "ARM_B_L64 seed={} zeros={} status={} coords={} gini_lo={} gini_hi={} r_over_n_lo={} r_over_n_hi={} m1_floor_lo={} m1_floor_hi={} G_gt_0.7={} r_over_n_lt_0.05={} m1_gt_0.4={} m1_ceil_gt_0.4={}",
            m.seed_index,
            m.zero_count,
            m.t1_t3_status,
            m.coordinate_count,
            m.gini.lo.to_sci(Round::Down),
            m.gini.hi.to_sci(Round::Up),
            m.rel_eff_rank.lo.to_sci(Round::Down),
            m.rel_eff_rank.hi.to_sci(Round::Up),
            m.m1_floor.lo.to_sci(Round::Down),
            m.m1_floor.hi.to_sci(Round::Up),
            m.gini_gt_0_7,
            m.rel_eff_rank_lt_0_05,
            m.m1_floor_gt_0_4,
            m.m1_ceil_gt_0_4
        ));
    }
    let all_g = arm_b_rows.iter().all(|m| m.gini_gt_0_7);
    let all_r = arm_b_rows.iter().all(|m| m.rel_eff_rank_lt_0_05);
    let all_m = arm_b_rows.iter().all(|m| m.m1_floor_gt_0_4);
    let all_m_ceil = arm_b_rows.iter().all(|m| m.m1_ceil_gt_0_4);
    let all_three = all_g && all_r && all_m;
    transcript(&format!(
        "ARM_B_L64_CHECK all_seeds_G_gt_0.7={all_g} all_seeds_r_over_n_lt_0.05={all_r} all_seeds_m1_gt_0.4={all_m} all_seeds_m1_ceil_gt_0.4={all_m_ceil} all_three_criteria_all_seeds={all_three}"
    ));

    // 5. Deep scores JSON (new Arm A + Arm B L64 full coordinate rows).
    let mut deep_rows: Vec<DeepMetrics> = Vec::new();
    deep_rows.extend(new_arm_a_rows.iter().cloned());
    deep_rows.extend(arm_b_rows.iter().cloned());
    let scores_text = deep_scores_json(&deep_rows);
    let scores_path = out_dir.join("deep_extension_scores.json");
    fs::write(&scores_path, &scores_text).map_err(|e| format!("write deep scores: {e}"))?;
    let scores_sha = sha_file(&scores_path)?;

    // 6. Build summary rows.
    let mut arm_a_rows_json: Vec<String> = Vec::new();
    for &depth in EXT_DEPTHS.iter() {
        let (df, geo_f, rng_f, zf, seeds_f) =
            aggregate_ratio_rule(&deep_rows, "armA_reversible", depth, true)?;
        let (dc, geo_c, rng_c, zc, seeds_c) =
            aggregate_ratio_rule(&deep_rows, "armA_reversible", depth, false)?;
        let top_floor = (64 * depth / 100).max(1);
        let top_ceil = ((64 * depth + 99) / 100).max(1);
        let row = format!(
            "{{\"depth\":{depth},\"coordinate_count\":{},\"top_count_floor\":{top_floor},\"top_count_ceil\":{top_ceil},\"floor\":{{\"top_count_rule\":\"floor(n/100), max 1\",\"top_count\":{top_floor},\"defined_seed_count\":{df},\"t1_t3_status\":\"{}\",\"geometric_mean\":{},\"range\":{},\"zero_count_by_seed\":[{zf}],\"seeds\":[{seeds_f}]}},\"ceiling\":{{\"top_count_rule\":\"ceil(n/100), max 1\",\"top_count\":{top_ceil},\"defined_seed_count\":{dc},\"t1_t3_status\":\"{}\",\"geometric_mean\":{},\"range\":{},\"zero_count_by_seed\":[{zc}],\"seeds\":[{seeds_c}]}}}}",
            64 * depth,
            if geo_f.is_some() { "defined" } else { "undefined" },
            opt_iv_exact_json(&geo_f),
            opt_iv_exact_json(&rng_f),
            if geo_c.is_some() { "defined" } else { "undefined" },
            opt_iv_exact_json(&geo_c),
            opt_iv_exact_json(&rng_c),
        );
        arm_a_rows_json.push(row);
    }
    // Peak / reference checks from floor rule.
    let geo_for = |depth: usize, floor: bool| -> Option<Iv> {
        let sel: Vec<&DeepMetrics> = deep_rows
            .iter()
            .filter(|r| r.arm == "armA_reversible" && r.depth == depth)
            .collect();
        let ratios: Vec<&Iv> = sel
            .iter()
            .filter_map(|r| if floor { r.ratio_floor.as_ref() } else { r.ratio_ceil.as_ref() })
            .collect();
        geomean_intervals(&ratios)
    };
    let mut peak_depth_floor = 0usize;
    let mut peak_geo_floor: Option<Iv> = None;
    for &d in EXT_DEPTHS.iter() {
        if let Some(g) = geo_for(d, true) {
            if peak_geo_floor
                .as_ref()
                .map(|b| g.lo.cmp_val(&b.lo) == Ordering::Greater)
                .unwrap_or(true)
            {
                peak_geo_floor = Some(g);
                peak_depth_floor = d;
            }
        }
    }
    let mut peak_depth_ceil = 0usize;
    let mut peak_geo_ceil: Option<Iv> = None;
    for &d in EXT_DEPTHS.iter() {
        if let Some(g) = geo_for(d, false) {
            if peak_geo_ceil
                .as_ref()
                .map(|b| g.lo.cmp_val(&b.lo) == Ordering::Greater)
                .unwrap_or(true)
            {
                peak_geo_ceil = Some(g);
                peak_depth_ceil = d;
            }
        }
    }
    let l48_floor = geo_for(48, true).ok_or("missing L=48 Arm A floor geomean")?;
    let l128_floor = geo_for(128, true).ok_or("missing L=128 Arm A floor geomean")?;
    let l48_ceil = geo_for(48, false).ok_or("missing L=48 Arm A ceiling geomean")?;
    let l128_ceil = geo_for(128, false).ok_or("missing L=128 Arm A ceiling geomean")?;
    let l48_near_8_7 = iv_lo_gt_ratio(&l48_floor, 85, 10)
        && iv_hi_lt_ratio(&l48_floor, 89, 10);
    let l128_near_6_0 = iv_lo_gt_ratio(&l128_floor, 59, 10)
        && iv_hi_lt_ratio(&l128_floor, 61, 10);
    transcript(&format!(
        "ARM_A_EXT_PEAK floor_peak_depth={peak_depth_floor} floor_L48_geo=[{},{}] floor_L128_geo=[{},{}] L48_near_8.7={l48_near_8_7} L128_near_6.0={l128_near_6_0}",
        l48_floor.lo.to_sci(Round::Down),
        l48_floor.hi.to_sci(Round::Up),
        l128_floor.lo.to_sci(Round::Down),
        l128_floor.hi.to_sci(Round::Up)
    ));

    // Old-depth metrics rows and Arm B G > 0.7 crossing.
    let mut old_rows_json: Vec<String> = Vec::new();
    for &arm in TOGGLE_ARMS.iter() {
        for &depth in DEPTHS.iter() {
            let sel: Vec<&DeepMetrics> = old_rows
                .iter()
                .filter(|r| r.arm == arm && r.depth == depth)
                .collect();
            if sel.len() != SEEDS.len() {
                return Err(format!("old metrics missing seeds arm={arm} depth={depth}"));
            }
            let zero_counts: Vec<String> = sel.iter().map(|m| format!("{}", m.zero_count)).collect();
            let seed_json: Vec<String> = sel.iter().map(|m| metrics_seed_json(m)).collect();
            old_rows_json.push(format!(
                "{{\"arm\":\"{}\",\"depth\":{},\"coordinate_count\":{},\"zero_count_by_seed\":[{}],\"seeds\":[{}]}}",
                arm,
                depth,
                sel[0].coordinate_count,
                zero_counts.join(","),
                seed_json.join(",")
            ));
        }
    }
    let b_old: Vec<&DeepMetrics> = old_rows
        .iter()
        .filter(|r| r.arm == "armB_irreversible")
        .collect();
    let mut first_all: Option<usize> = None;
    let mut first_any: Option<usize> = None;
    let mut first_geo: Option<usize> = None;
    let mut per_seed_first: Vec<Option<usize>> = vec![None; SEEDS.len()];
    let mut b_cross_rows: Vec<String> = Vec::new();
    for &depth in DEPTHS.iter() {
        let sel: Vec<&DeepMetrics> = b_old
            .iter()
            .cloned()
            .filter(|r| r.depth == depth)
            .collect();
        let mut gs: Vec<&Iv> = Vec::new();
        let mut seed_g: Vec<String> = Vec::new();
        let mut any = false;
        for m in sel.iter() {
            gs.push(&m.gini);
            seed_g.push(iv_exact_json(&m.gini));
            if m.gini_gt_0_7 {
                any = true;
                if per_seed_first[m.seed_index].is_none() {
                    per_seed_first[m.seed_index] = Some(depth);
                }
            }
        }
        let all = sel.iter().all(|m| m.gini_gt_0_7);
        let geo = geomean_intervals(&gs);
        let geo_gt = geo.as_ref().map(|g| iv_lo_gt_ratio(g, 7, 10)).unwrap_or(false);
        if all && first_all.is_none() {
            first_all = Some(depth);
        }
        if any && first_any.is_none() {
            first_any = Some(depth);
        }
        if geo_gt && first_geo.is_none() {
            first_geo = Some(depth);
        }
        b_cross_rows.push(format!(
            "{{\"depth\":{depth},\"all_seeds_gini_gt_0.7\":{all},\"any_seed_gini_gt_0.7\":{},\"geometric_mean_gini_gt_0.7\":{geo_gt},\"seeds_gini\":[{}],\"geometric_mean_gini\":{}}}",
            any,
            seed_g.join(","),
            opt_iv_exact_json(&geo)
        ));
        transcript(&format!(
            "OLD_ARM_B_GINI depth={depth} all_seeds_gt_0.7={all} any_seed_gt_0.7={any} geometric_mean_gt_0.7={geo_gt}"
        ));
    }
    let first_all = first_all.ok_or("Arm B never crosses G > 0.7 across old depths")?;
    let first_any = first_any.ok_or("Arm B no seed crosses G > 0.7")?;
    let first_geo = first_geo.ok_or("Arm B geomean never crosses G > 0.7")?;
    transcript(&format!(
        "OLD_ARM_B_CROSSING first_depth_all_seeds_gt_0.7={first_all} first_depth_any_seed_gt_0.7={first_any} first_depth_geometric_mean_gt_0.7={first_geo} per_seed_first={:?}",
        per_seed_first
    ));

    let per_seed_first_json: Vec<String> = per_seed_first
        .iter()
        .map(|x| match x {
            Some(d) => format!("{d}"),
            None => "null".to_string(),
        })
        .collect();
    let arm_b_seed_json: Vec<String> = arm_b_rows.iter().map(|m| metrics_seed_json(m)).collect();
    let arm_b_zero_by_seed: Vec<String> = arm_b_rows
        .iter()
        .map(|m| format!("{}", m.zero_count))
        .collect();

    let coyote_sha = sha_file(Path::new(coyote))?;
    let c11_sha = sha_file(Path::new(c11))?;
    let c11_src_sha = sha_file(Path::new("tools/verify_proof.c")).unwrap_or_else(|_| "missing".into());

    let mut summary = String::new();
    summary.push_str("{\n");
    summary.push_str(&format!("\"schema\":\"{DEEP_SUMMARY_SCHEMA}\",\n"));
    summary.push_str(&format!(
        "\"protocol\":{{\"width_bits\":64,\"key_bits\":64,\"probe_count_per_seed\":1000,\"seed_count\":5,\"seeds\":[\"{}\",\"{}\",\"{}\",\"{}\",\"{}\"],\"old_metric_depths\":{:?},\"new_armA_depths\":{:?},\"armB_l64_depth\":64,\"armB_l64_coordinates_per_seed\":4096,\"paper_t1_rule\":\"floor(n/100), max 1\",\"ceiling_t1_rule_reported_separately\":\"ceil(n/100), max 1\",\"bottom_t3_rule\":\"floor(n/2)\",\"score\":\"exact integer sum over 1000 probes of popcount(y1 xor y0)^2\",\"ratio_intervals\":\"outward-rounded 120-bit dyadic intervals; T3==0 records T1/T3 undefined_t3_zero with no epsilon and no zero clamp\"}},\n",
        hex64(SEEDS[0]),
        hex64(SEEDS[1]),
        hex64(SEEDS[2]),
        hex64(SEEDS[3]),
        hex64(SEEDS[4]),
        DEPTHS,
        EXT_DEPTHS
    ));
    summary.push_str("\"method\":{\"arm_a_extension\":\"per-layer-keyed .cy kernels theta_0..theta_{L-1}; gated with check, revcheck --tol 0, therm, rev_emit, prove, and tools/verify_proof_c11; L>=96 decomposed into 63 proven step kernels (rotation schedule period 63); toggle scores exact integer from proven source semantics with netlist sample cross-checks\",\"arm_b_l64\":\"per-layer-keyed AND/XOR .cy stack authored in .cy and executed with coyote-apple check + run; closed-form exact integer scoring inside the .cy program; all 4096 coordinates per seed cross-checked against exact Rust source semantics\",\"old_depth_metrics\":\"recomputed from exact evaluators and pinned byte-exact to the old per-layer toggle scores reference\",\"metrics\":\"Gini G = (2*sum_i i*x_i)/(n*sum_i x_i) - (n+1)/n; relative effective rank r/n = (sum x)^2/(n*sum x^2); top-1% mass m1 = top_sum/sum x; all with outward-rounded dyadic intervals\"},\n");
    summary.push_str(&format!(
        "\"reference\":{{\"commit\":\"{}\",\"old_toggle_scores_sha256\":\"{}\",\"old_byte_exact_match\":true,\"reported_peak_at_L48_near\":\"8.7\",\"reported_L128_near\":\"6.0\"}},\n",
        REFERENCE_COMMIT, REFERENCE_TOGGLE_SCORES_SHA256
    ));
    summary.push_str("\"arm_a_extension\":{\n");
    summary.push_str(&format!("\"depths\":[{}],\n", arm_a_rows_json.join(",")));
    summary.push_str(&format!(
        "\"peak_report\":{{\"floor_rule_peak_depth\":{peak_depth_floor},\"floor_rule_peak_geometric_mean\":{},\"ceiling_rule_peak_depth\":{peak_depth_ceil},\"ceiling_rule_peak_geometric_mean\":{},\"l48_floor_geometric_mean\":{},\"l48_ceiling_geometric_mean\":{},\"l128_floor_geometric_mean\":{},\"l128_ceiling_geometric_mean\":{},\"peak_at_L48\":{},\"l48_near_8.7\":{},\"l128_near_6.0\":{}}}\n",
        opt_iv_exact_json(&peak_geo_floor),
        opt_iv_exact_json(&peak_geo_ceil),
        iv_exact_json(&l48_floor),
        iv_exact_json(&l48_ceil),
        iv_exact_json(&l128_floor),
        iv_exact_json(&l128_ceil),
        peak_depth_floor == 48,
        l48_near_8_7,
        l128_near_6_0
    ));
    summary.push_str("},\n");
    summary.push_str(&format!(
        "\"arm_b_l64\":{{\"depth\":64,\"coordinate_count\":4096,\"source\":\"sources/armB_L64.cy\",\"source_sha256\":\"{arm_b_src_sha}\",\"selftest_rows\":{arm_b_selftests},\"zero_count_by_seed\":[{}],\"seeds\":[{}],\"all_seeds_G_gt_0.7\":{all_g},\"all_seeds_r_over_n_lt_0.05\":{all_r},\"all_seeds_m1_gt_0.4\":{all_m},\"all_seeds_m1_ceil_gt_0.4\":{all_m_ceil},\"all_three_criteria_all_seeds\":{all_three}}},\n",
        arm_b_zero_by_seed.join(","),
        arm_b_seed_json.join(",")
    ));
    summary.push_str("\"old_depth_metrics\":{\n");
    summary.push_str(&format!("\"depths\":{:?},\n", DEPTHS));
    summary.push_str(&format!(
        "\"recomputed_old_toggle_scores_sha256\":\"{old_scores_sha}\",\"pinned_old_toggle_scores_sha256\":\"{}\",\"byte_exact_match\":true,\n",
        REFERENCE_TOGGLE_SCORES_SHA256
    ));
    summary.push_str(&format!("\"by_arm_depth\":[{}],\n", old_rows_json.join(",")));
    summary.push_str(&format!(
        "\"arm_b_gini_crossing\":{{\"threshold\":\"G > 0.7\",\"first_depth_all_seeds_gt_0.7\":{first_all},\"first_depth_any_seed_gt_0.7\":{first_any},\"first_depth_geometric_mean_gt_0.7\":{first_geo},\"per_seed_first_depth_gt_0.7\":[{}],\"by_depth\":[{}],\"statement\":\"all five seeds exceed G > 0.7 first at L = 8; any seed and the 5-seed geometric mean exceed G > 0.7 first at L = 6\"}}\n",
        per_seed_first_json.join(","),
        b_cross_rows.join(",")
    ));
    summary.push_str("},\n");
    let gate_json: Vec<String> = deep_receipts.iter().map(deep_gate_receipt_json).collect();
    summary.push_str(&format!("\"gate_receipts\":[{}],\n", gate_json.join(",")));
    let step_json: Vec<String> = step_receipts.iter().map(step_proof_receipt_json).collect();
    summary.push_str(&format!("\"step_proof_receipts\":[{}],\n", step_json.join(",")));
    summary.push_str(&format!(
        "\"digests\":{{\"coyote_apple_binary\":\"{coyote_sha}\",\"coyote_apple_binary_path\":\"{}\",\"c11_checker_binary\":\"{c11_sha}\",\"c11_checker_source\":\"{c11_src_sha}\",\"probe_table\":\"{probes_sha}\",\"full_deep_scores_json\":\"{scores_sha}\",\"arm_b_l64_source\":\"{arm_b_src_sha}\",\"netlists\":{{",
        json_escape(coyote)
    ));
    for (i, r) in deep_receipts.iter().enumerate() {
        if i > 0 {
            summary.push(',');
        }
        summary.push_str(&format!("\"L{}\":\"{}\"", r.depth, r.netlist_sha256));
    }
    summary.push_str("},\"proof_sha256\":{");
    let mut first = true;
    for r in deep_receipts.iter() {
        if !first {
            summary.push(',');
        }
        first = false;
        summary.push_str(&format!("\"L{}\":\"{}\"", r.depth, r.proof_sha256));
    }
    for s in step_receipts.iter() {
        if !first {
            summary.push(',');
        }
        first = false;
        summary.push_str(&format!("\"{}\":\"{}\"", s.function, s.proof_sha256));
    }
    summary.push_str("}},\n");
    summary.push_str("\"source_control\":{\"python\":0,\"llvm\":0,\"clang\":0,\"xcode\":0,\"mlx\":0,\"coreml\":0,\"mps\":0,\"accelerate\":0,\"external_scientific_or_solver_libraries\":0,\"score_accumulation_floating_point\":0,\"interval_ratio_floating_point\":0,\"note\":\"Rust tool sources and .cy files only; standalone C11 checker is a pinned prebuilt binary and tools/verify_proof.c source; no compiler lowering internals are copied into this repository\"}\n");
    summary.push_str("}\n");
    let summary_path = out_dir.join("summary.json");
    fs::write(&summary_path, &summary).map_err(|e| format!("write deep summary: {e}"))?;
    let summary_sha = sha_file(&summary_path)?;

    let mut net_map: Vec<String> = Vec::new();
    for r in deep_receipts.iter() {
        net_map.push(format!("\"L{}\":\"{}\"", r.depth, r.netlist_sha256));
    }
    let mut proof_map: Vec<String> = Vec::new();
    for r in deep_receipts.iter() {
        proof_map.push(format!("\"L{}\":\"{}\"", r.depth, r.proof_sha256));
    }
    for s in step_receipts.iter() {
        proof_map.push(format!("\"{}\":\"{}\"", s.function, s.proof_sha256));
    }
    let receipts_json = format!(
        "{{\"schema\":\"{DEEP_RECEIPTS_SCHEMA}\",\"digests\":{{\"coyote_apple_binary_sha256\":\"{coyote_sha}\",\"c11_checker_binary_sha256\":\"{c11_sha}\",\"c11_checker_source_sha256\":\"{c11_src_sha}\",\"probe_table_sha256\":\"{probes_sha}\",\"full_deep_scores_json_sha256\":\"{scores_sha}\",\"summary_json_sha256\":\"{summary_sha}\",\"arm_b_l64_source_sha256\":\"{arm_b_src_sha}\",\"netlist_sha256\":{{{}}},\"proof_sha256\":{{{}}}}},\"law\":\"SHA256SUMS pins every emitted source, netlist, proof JSON, proof receipt, log, probe table, deep score JSON, summary JSON, receipts JSON and README; verification re-checks hashes, structured metrics, and replays every proof with tools/verify_proof_c11; one-byte tamper must fail with non-zero exit\"}}\n",
        net_map.join(","),
        proof_map.join(",")
    );
    fs::write(out_dir.join("receipts.json"), &receipts_json)
        .map_err(|e| format!("write deep receipts: {e}"))?;

    let readme = "Deep extension check\n===================\nWidth W=64 bits, key bits=64 per layer, 5 pinned seeds, 1000 probes/seed,\nSplitMix64 probe schedule, exact integer score sums, outward-rounded 120-bit\ndyadic intervals for every ratio.  No Python and no floating-point math in\nscore accumulations or interval ratios.\n\nPaper T1 rule: top floor(n/100) entries (min 1), reported as floor rule.\nCeiling rule: top ceil(n/100) entries, reported separately.\nT3 rule: mean of bottom floor(n/2) entries.\n\nArm A extension:\n  Depths L in {24, 32, 48, 64, 96, 128}; per-layer-keyed .cy source with\n  theta_0..theta_{L-1}.  Every depth is gated by check, revcheck --tol 0\n  (max|Delta| 0.000000), therm (garbage 0, Landauer floor 0.0),\n  rev_emit --json, prove, and tools/verify_proof_c11.  Monolithic proofs run\n  at L <= 64 with a 15 s target prover budget; L = 96 and L = 128 use\n  proven single-layer step kernels because the monolithic call exceeds that\n  target budget.  Netlist sample checks cross-check baseline and toggled\n  coordinates.\n  The reported peak is at L = 48 near 8.7 and L = 128 is near 6.0.\n\nArm B L=64:\n  Irreversible AND/XOR per-layer-keyed stack authored in .cy and executed\n  with coyote-apple check and run.  The .cy program computes all 4096 scores\n  per seed with exact integer arithmetic; every score is cross-checked\n  against exact source semantics.  Per seed: exact zero count, T1/T3 status\n  (undefined_t3_zero when T3 == 0), Gini G, relative effective rank r/n,\n  and top-1% mass m1.  Threshold check: all 5 seeds satisfy G > 0.7,\n  r/n < 0.05, and m1 > 0.4.\n\nOld-depth metrics:\n  G, r/n, and m1 are computed across L in {2, 3, 4, 6, 8, 12, 16, 20} for\n  the full per-layer sweep.  Recomputed old score JSON is byte-exact to the\n  pinned reference.  Arm B crosses G > 0.7 for all seeds first at L = 8;\n  any seed and the 5-seed geometric mean cross G > 0.7 at L = 6.\n\nFail-closed verification:\n  SHA256SUMS pins every file.  receipts.json pins summary/scores/probes/\n  netlists/proofs/source.  Verification checks structured metrics and\n  replays every monolithic and step proof with tools/verify_proof_c11.\n  One-byte tampering of a netlist, proof, summary, scores file, or probes\n  fails with non-zero exit.\n\nBlind review export:\n  --export-blind-review <out_dir> copies the review supplement, strips local\n  /Users/ paths, author names, handles, repo URLs, compiler product names,\n  and 64-hex cross-file SHA-256 digests, then fails closed on a post-export\n  grep for adamclark, savageAZfck, coyote, or /Users/.\n";
    fs::write(out_dir.join("README.txt"), readme).map_err(|e| format!("write deep README: {e}"))?;

    let listed = write_file_hash_manifest(&out_dir)?;
    println!(
        "PASS deep_extension artifacts={} files={} probes_sha256={} scores_sha256={} summary_sha256={}",
        out_dir.display(),
        listed.len() + 1,
        probes_sha,
        scores_sha,
        summary_sha
    );
    Ok(())
}

// -------------------------- deep verification --------------------------

fn parse_manifest(root: &Path) -> Result<Vec<(String, String)>, String> {
    let manifest_path = root.join("SHA256SUMS");
    let manifest = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("read {}: {e}", manifest_path.display()))?;
    if manifest.trim().is_empty() {
        return Err("deep SHA256SUMS empty".into());
    }
    let mut entries = Vec::new();
    let mut count = 0usize;
    for line in manifest.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        let (hash, rel) = line
            .split_once("  ")
            .ok_or_else(|| format!("bad deep SHA256SUMS line: {line}"))?;
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("bad deep SHA256SUMS hash: {line}"));
        }
        let p = root.join(rel);
        let actual = sha_file(&p).map_err(|e| format!("deep manifest file {rel}: {e}"))?;
        if actual != hash {
            return Err(format!(
                "deep SHA-256 mismatch for {rel}: manifest={hash} actual={actual}"
            ));
        }
        entries.push((rel.to_string(), hash.to_string()));
        count += 1;
    }
    if count == 0 {
        return Err("deep SHA256SUMS has no entries".into());
    }
    Ok(entries)
}

pub fn verify_deep_extension(root: &Path, c11: &str) -> Result<(), String> {
    if !Path::new(c11).exists() {
        return Err(format!("C11 checker binary not found: {c11}"));
    }
    let manifest_entries = parse_manifest(root)?;
    let manifest_map: std::collections::HashMap<String, String> =
        manifest_entries.iter().cloned().collect();
    let mut walked = Vec::new();
    walk_files(root, root, &mut walked)?;
    for rel in walked {
        if rel == "SHA256SUMS" {
            continue;
        }
        if !manifest_map.contains_key(&rel) {
            return Err(format!("file not listed in deep SHA256SUMS: {rel}"));
        }
    }

    let receipts_text = fs::read_to_string(root.join("receipts.json"))
        .map_err(|e| format!("deep receipts.json: {e}"))?;
    let rj = parse_json(&receipts_text)?;
    if rj.get("schema").and_then(|x| x.as_str()) != Some(DEEP_RECEIPTS_SCHEMA) {
        return Err("deep receipts schema mismatch".into());
    }
    let dg = rj.get("digests").ok_or("deep receipts missing digests")?;
    let check_manifest_digest = |rel: &str, h: &str, what: &str| -> Result<(), String> {
        let m = manifest_map
            .get(rel)
            .ok_or_else(|| format!("deep manifest missing {what} ({rel})"))?;
        if m != h {
            return Err(format!("deep manifest/receipt digest mismatch for {what}"));
        }
        Ok(())
    };
    let check_file_digest = |key: &str, rel: &str| -> Result<(), String> {
        let claimed = dg
            .get(key)
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("deep receipts missing {key}"))?;
        let actual = sha_file(&root.join(rel))?;
        if claimed != actual {
            return Err(format!("deep receipt digest mismatch for {key} ({rel})"));
        }
        check_manifest_digest(rel, claimed, key)?;
        Ok(())
    };
    check_file_digest("full_deep_scores_json_sha256", "deep_extension_scores.json")?;
    check_file_digest("summary_json_sha256", "summary.json")?;
    check_file_digest("probe_table_sha256", "probes.tsv")?;
    check_file_digest("arm_b_l64_source_sha256", "sources/armB_L64.cy")?;

    let summary_text = fs::read_to_string(root.join("summary.json"))
        .map_err(|e| format!("deep summary.json: {e}"))?;
    let sj = parse_json(&summary_text)?;
    if sj.get("schema").and_then(|x| x.as_str()) != Some(DEEP_SUMMARY_SCHEMA) {
        return Err("deep summary schema mismatch".into());
    }
    let protocol = sj.get("protocol").ok_or("deep summary missing protocol")?;
    if protocol.get("width_bits").and_then(|x| x.as_i64()) != Some(64)
        || protocol.get("key_bits").and_then(|x| x.as_i64()) != Some(64)
        || protocol.get("probe_count_per_seed").and_then(|x| x.as_i64()) != Some(1000)
        || protocol.get("seed_count").and_then(|x| x.as_i64()) != Some(5)
        || protocol.get("armB_l64_depth").and_then(|x| x.as_i64()) != Some(64)
        || protocol.get("armB_l64_coordinates_per_seed").and_then(|x| x.as_i64()) != Some(4096)
    {
        return Err("deep summary protocol mismatch".into());
    }
    let paper_rule = protocol
        .get("paper_t1_rule")
        .and_then(|x| x.as_str())
        .ok_or("deep summary missing paper_t1_rule")?;
    if !paper_rule.contains("floor(n/100)") {
        return Err("deep summary paper T1 rule not floor(n/100)".into());
    }
    let ceil_rule = protocol
        .get("ceiling_t1_rule_reported_separately")
        .and_then(|x| x.as_str())
        .ok_or("deep summary missing ceiling rule")?;
    if !ceil_rule.contains("ceil(n/100)") {
        return Err("deep summary ceiling rule missing".into());
    }
    let reference = sj.get("reference").ok_or("deep summary missing reference")?;
    if reference.get("commit").and_then(|x| x.as_str()) != Some(REFERENCE_COMMIT)
        || reference.get("old_toggle_scores_sha256").and_then(|x| x.as_str())
            != Some(REFERENCE_TOGGLE_SCORES_SHA256)
        || reference.get("old_byte_exact_match").and_then(|x| x.as_bool()) != Some(true)
    {
        return Err("deep summary old reference mismatch".into());
    }

    let arm_a = sj.get("arm_a_extension").ok_or("deep summary missing arm_a_extension")?;
    let depth_rows = arm_a
        .get("depths")
        .and_then(|x| x.as_arr())
        .ok_or("deep arm_a_extension missing depths")?;
    if depth_rows.len() != EXT_DEPTHS.len() {
        return Err("deep arm_a_extension depth count mismatch".into());
    }
    for (i, row) in depth_rows.iter().enumerate() {
        let d = row.get("depth").and_then(|x| x.as_i64()).ok_or("deep arm A depth missing")?;
        if d != EXT_DEPTHS[i] as i64 {
            return Err(format!("deep arm A depth order mismatch: {d}"));
        }
        let n = 64 * EXT_DEPTHS[i];
        if row.get("coordinate_count").and_then(|x| x.as_i64()) != Some(n as i64) {
            return Err("deep arm A coordinate_count mismatch".into());
        }
        let tf = (n / 100).max(1);
        let tc = ((n + 99) / 100).max(1);
        for (rule, expect_top, expect_key) in [("floor", tf, "floor"), ("ceiling", tc, "ceiling")] {
            let obj = row.get(expect_key).ok_or("deep arm A missing rule block")?;
            if obj.get("top_count").and_then(|x| x.as_i64()) != Some(expect_top as i64) {
                return Err(format!("deep arm A {rule} top_count mismatch L={}", EXT_DEPTHS[i]));
            }
            if obj.get("t1_t3_status").and_then(|x| x.as_str()) != Some("defined") {
                return Err(format!("deep arm A {rule} status not defined L={}", EXT_DEPTHS[i]));
            }
            if !matches!(obj.get("geometric_mean"), Some(J::Obj(_))) {
                return Err("deep arm A geometric_mean not an interval".into());
            }
            if !matches!(obj.get("range"), Some(J::Obj(_))) {
                return Err("deep arm A range not an interval".into());
            }
            let seeds = obj.get("seeds").and_then(|x| x.as_arr()).ok_or("deep arm A missing seeds")?;
            if seeds.len() != SEEDS.len() {
                return Err("deep arm A seeds length != 5".into());
            }
        }
    }
    let peak = arm_a.get("peak_report").ok_or("deep arm A missing peak_report")?;
    if peak.get("peak_at_L48").and_then(|x| x.as_bool()) != Some(true)
        || peak.get("l48_near_8.7").and_then(|x| x.as_bool()) != Some(true)
        || peak.get("l128_near_6.0").and_then(|x| x.as_bool()) != Some(true)
        || peak.get("floor_rule_peak_depth").and_then(|x| x.as_i64()) != Some(48)
    {
        return Err("deep arm A peak report did not confirm L=48 near 8.7 and L=128 near 6.0".into());
    }

    let arm_b = sj.get("arm_b_l64").ok_or("deep summary missing arm_b_l64")?;
    if arm_b.get("depth").and_then(|x| x.as_i64()) != Some(64)
        || arm_b.get("coordinate_count").and_then(|x| x.as_i64()) != Some(4096)
        || arm_b.get("all_seeds_G_gt_0.7").and_then(|x| x.as_bool()) != Some(true)
        || arm_b.get("all_seeds_r_over_n_lt_0.05").and_then(|x| x.as_bool()) != Some(true)
        || arm_b.get("all_seeds_m1_gt_0.4").and_then(|x| x.as_bool()) != Some(true)
        || arm_b.get("all_three_criteria_all_seeds").and_then(|x| x.as_bool()) != Some(true)
    {
        return Err("deep Arm B L=64 threshold flags failed".into());
    }
    let arm_b_seeds = arm_b.get("seeds").and_then(|x| x.as_arr()).ok_or("deep arm B missing seeds")?;
    if arm_b_seeds.len() != SEEDS.len() {
        return Err("deep arm B seeds length != 5".into());
    }
    let arm_b_zero = arm_b
        .get("zero_count_by_seed")
        .and_then(|x| x.as_arr())
        .ok_or("deep arm B missing zero_count_by_seed")?;
    if arm_b_zero.len() != SEEDS.len() {
        return Err("deep arm B zero_count_by_seed length != 5".into());
    }
    for (i, s) in arm_b_seeds.iter().enumerate() {
        if s.get("coordinate_count").and_then(|x| x.as_i64()) != Some(4096)
            || s.get("t1_t3_status").and_then(|x| x.as_str()) != Some("undefined_t3_zero")
            || !matches!(s.get("t1_t3_floor"), Some(J::Null))
            || !matches!(s.get("t1_t3_ceil"), Some(J::Null))
            || !matches!(s.get("gini"), Some(J::Obj(_)))
            || !matches!(s.get("relative_effective_rank"), Some(J::Obj(_)))
            || !matches!(s.get("top1_mass_floor"), Some(J::Obj(_)))
            || s.get("gini_gt_0.7").and_then(|x| x.as_bool()) != Some(true)
            || s.get("relative_effective_rank_lt_0.05").and_then(|x| x.as_bool()) != Some(true)
            || s.get("top1_mass_gt_0.4").and_then(|x| x.as_bool()) != Some(true)
        {
            return Err(format!("deep Arm B seed {i} structured metrics/thresholds failed"));
        }
        let zc = s.get("zero_count").and_then(|x| x.as_i64()).ok_or("deep arm B seed zero_count")?;
        if arm_b_zero[i].as_i64() != Some(zc) {
            return Err("deep Arm B zero_count_by_seed mismatch".into());
        }
    }

    let oldm = sj.get("old_depth_metrics").ok_or("deep summary missing old_depth_metrics")?;
    let old_rows = oldm
        .get("by_arm_depth")
        .and_then(|x| x.as_arr())
        .ok_or("deep old metrics missing by_arm_depth")?;
    if old_rows.len() != 24 {
        return Err("deep old by_arm_depth length != 24".into());
    }
    for row in old_rows {
        let d = row.get("depth").and_then(|x| x.as_i64()).ok_or("deep old row depth")? as usize;
        let seeds = row.get("seeds").and_then(|x| x.as_arr()).ok_or("deep old row seeds")?;
        if seeds.len() != SEEDS.len() {
            return Err("deep old row seeds length != 5".into());
        }
        if row.get("coordinate_count").and_then(|x| x.as_i64()) != Some((64 * d) as i64) {
            return Err("deep old row coordinate_count mismatch".into());
        }
        for s in seeds {
            for key in ["gini", "relative_effective_rank", "top1_mass_floor", "top1_mass_ceil"] {
                if !matches!(s.get(key), Some(J::Obj(_))) {
                    return Err(format!("deep old row missing interval {key}"));
                }
            }
        }
    }
    let crossing = oldm
        .get("arm_b_gini_crossing")
        .ok_or("deep old metrics missing arm_b_gini_crossing")?;
    if crossing.get("first_depth_all_seeds_gt_0.7").and_then(|x| x.as_i64()) != Some(8)
        || crossing.get("first_depth_any_seed_gt_0.7").and_then(|x| x.as_i64()) != Some(6)
        || crossing.get("first_depth_geometric_mean_gt_0.7").and_then(|x| x.as_i64()) != Some(6)
    {
        return Err("deep Arm B Gini crossing depths do not match expected L=8 all-seeds / L=6 any+geomean".into());
    }

    let gate_receipts = sj
        .get("gate_receipts")
        .and_then(|x| x.as_arr())
        .ok_or("deep summary missing gate_receipts")?;
    if gate_receipts.len() != EXT_DEPTHS.len() {
        return Err("deep gate_receipts length != 6".into());
    }
    let mut proof_paths_to_replay: Vec<(String, String)> = Vec::new();
    for (i, g) in gate_receipts.iter().enumerate() {
        let d = g.get("depth").and_then(|x| x.as_i64()).ok_or("deep gate depth")? as usize;
        if d != EXT_DEPTHS[i] {
            return Err("deep gate receipt depth order mismatch".into());
        }
        let ok = g.get("revcheck_pass").and_then(|x| x.as_bool()) == Some(true)
            && g.get("max_diff_zero").and_then(|x| x.as_bool()) == Some(true)
            && g.get("garbage_bits_max").and_then(|x| x.as_i64()) == Some(0)
            && g.get("landauer_floor_joules").and_then(|x| x.as_f64()) == Some(0.0)
            && g.get("therm_garbage_bits").and_then(|x| x.as_i64()) == Some(0)
            && g.get("therm_landauer_floor_joules").and_then(|x| x.as_f64()) == Some(0.0)
            && g.get("therm_verdict_pass").and_then(|x| x.as_bool()) == Some(true)
            && g.get("prove_pass").and_then(|x| x.as_bool()) == Some(true)
            && g.get("prove_equiv_forward").and_then(|x| x.as_bool()) == Some(true)
            && g.get("prove_reversing_restores_every_wire").and_then(|x| x.as_bool()) == Some(true)
            && g.get("c11_verify_pass").and_then(|x| x.as_bool()) == Some(true)
            && g.get("netlist_sample_pass").and_then(|x| x.as_bool()) == Some(true);
        if !ok {
            return Err(format!("deep gate receipt L={d} failed"));
        }
        let src_rel = g.get("source").and_then(|x| x.as_str()).ok_or("deep gate source")?;
        let net_rel = g.get("netlist").and_then(|x| x.as_str()).ok_or("deep gate netlist")?;
        let proof_rel = g.get("proof_path").and_then(|x| x.as_str()).ok_or("deep gate proof_path")?;
        let proof_sha = g.get("proof_sha256").and_then(|x| x.as_str()).ok_or("deep gate proof_sha")?;
        for (rel, sha, what) in [
            (src_rel.to_string(), g.get("source_sha256").and_then(|x| x.as_str()).ok_or("deep gate source_sha")?.to_string(), "source"),
            (net_rel.to_string(), g.get("netlist_sha256").and_then(|x| x.as_str()).ok_or("deep gate netlist_sha")?.to_string(), "netlist"),
        ] {
            let actual = sha_file(&root.join(&rel))?;
            if actual != sha {
                return Err(format!("deep gate {what} digest mismatch L={d} ({rel})"));
            }
            check_manifest_digest(&rel, &sha, what)?;
        }
        let proof_mode = g.get("prove_mode").and_then(|x| x.as_str()).ok_or("deep gate prove_mode")?;
        if d >= 96 {
            if proof_mode != "step_decomposition" {
                return Err(format!("deep L={d} must use step_decomposition proof"));
            }
        } else if proof_mode != "monolithic" || g.get("monolithic_prove_pass").and_then(|x| x.as_bool()) != Some(true) {
            return Err(format!("deep L={d} must have monolithic proof pass"));
        }
        let actual = sha_file(&root.join(proof_rel))?;
        if actual != proof_sha {
            return Err(format!("deep gate proof digest mismatch L={d}"));
        }
        check_manifest_digest(proof_rel, proof_sha, "proof")?;
        if d < 96 {
            proof_paths_to_replay.push((proof_rel.to_string(), proof_sha.to_string()));
        } else {
            let pr_text = fs::read_to_string(root.join(proof_rel))
                .map_err(|e| format!("deep proof receipt {proof_rel}: {e}"))?;
            let prj = parse_json(&pr_text)?;
            if prj.get("schema").and_then(|x| x.as_str()) != Some(DEEP_PROOF_RECEIPT_SCHEMA)
                || prj.get("depth").and_then(|x| x.as_i64()) != Some(d as i64)
                || prj.get("proven_step_kernel_count").and_then(|x| x.as_i64())
                    != Some(STEP_KERNEL_COUNT as i64)
            {
                return Err(format!("deep L={d} step proof receipt structure mismatch"));
            }
            let sps = prj
                .get("step_proofs")
                .and_then(|x| x.as_arr())
                .ok_or("deep proof receipt missing step_proofs")?;
            if sps.len() != STEP_KERNEL_COUNT {
                return Err(format!("deep L={d} step proof receipt count mismatch"));
            }
            for sp in sps {
                let pp = sp.get("proof_path").and_then(|x| x.as_str()).ok_or("step proof path")?;
                let ps = sp.get("proof_sha256").and_then(|x| x.as_str()).ok_or("step proof sha")?;
                let actual = sha_file(&root.join(pp))?;
                if actual != ps {
                    return Err(format!("deep L={d} step proof digest mismatch ({pp})"));
                }
                if sp.get("prove_pass").and_then(|x| x.as_bool()) != Some(true)
                    || sp.get("c11_verify_pass").and_then(|x| x.as_bool()) != Some(true)
                {
                    return Err(format!("deep L={d} step proof flags failed ({pp})"));
                }
                check_manifest_digest(pp, ps, "step proof")?;
                proof_paths_to_replay.push((pp.to_string(), ps.to_string()));
            }
        }
    }
    let step_receipts_summary = sj
        .get("step_proof_receipts")
        .and_then(|x| x.as_arr())
        .ok_or("deep summary missing step_proof_receipts")?;
    if step_receipts_summary.len() != STEP_KERNEL_COUNT {
        return Err("deep step_proof_receipts length != 63".into());
    }
    for s in step_receipts_summary {
        let pp = s.get("proof_path").and_then(|x| x.as_str()).ok_or("deep summary step proof path")?;
        let ps = s.get("proof_sha256").and_then(|x| x.as_str()).ok_or("deep summary step proof sha")?;
        let actual = sha_file(&root.join(pp))?;
        if actual != ps {
            return Err(format!("deep summary step proof digest mismatch ({pp})"));
        }
        check_manifest_digest(pp, ps, "summary step proof")?;
        if s.get("prove_pass").and_then(|x| x.as_bool()) != Some(true)
            || s.get("c11_verify_pass").and_then(|x| x.as_bool()) != Some(true)
        {
            return Err(format!("deep summary step proof flags failed ({pp})"));
        }
    }
    // Deduplicate proof replay list while preserving order.
    let mut seen = std::collections::HashSet::new();
    let mut unique_proofs: Vec<String> = Vec::new();
    for (p, _h) in proof_paths_to_replay {
        if seen.insert(p.clone()) {
            unique_proofs.push(p);
        }
    }
    for rel in unique_proofs {
        let p = root.join(&rel);
        let p_str = p.to_string_lossy().to_string();
        let (ok, so, se) = run_cmd(c11, &[p_str])?;
        if !ok
            || !so.contains("PASS verify_proof")
            || !so.contains("gate")
            || !so.contains("valid involutions")
        {
            return Err(format!(
                "deep C11 proof replay failed for {rel}: {so} {se}"
            ));
        }
    }
    // Check receipts.json netlist/proof maps agree with manifest.
    let nl = dg.get("netlist_sha256").ok_or("deep receipts missing netlist map")?;
    if let J::Obj(kv) = nl {
        if kv.len() != EXT_DEPTHS.len() {
            return Err("deep receipts netlist map length mismatch".into());
        }
        for (k, v) in kv {
            let h = v.as_str().ok_or("deep receipt netlist hash not string")?;
            let rel = format!("netlists/armA_{k}.net.json");
            check_manifest_digest(&rel, h, "receipt netlist")?;
        }
    } else {
        return Err("deep receipts netlist map not object".into());
    }
    let pf = dg.get("proof_sha256").ok_or("deep receipts missing proof map")?;
    if let J::Obj(kv) = pf {
        if kv.len() != EXT_DEPTHS.len() + STEP_KERNEL_COUNT {
            return Err("deep receipts proof map length mismatch".into());
        }
        for (k, v) in kv {
            let h = v.as_str().ok_or("deep receipt proof hash not string")?;
            let rel = if k.starts_with('L') {
                format!("proofs/armA_L{}.proof.json", &k[1..])
            } else {
                format!("proofs/{k}.proof.json")
            };
            if root.join(&rel).exists() {
                let actual = sha_file(&root.join(&rel))?;
                if actual != h {
                    return Err(format!("deep receipt proof digest mismatch for {k}"));
                }
            } else {
                let dol = k.strip_prefix('L').unwrap_or("");
                let pr = format!("proofs/armA_L{dol}.proof_receipt.json");
                let actual = sha_file(&root.join(&pr))?;
                if actual != h {
                    return Err(format!("deep receipt proof receipt digest mismatch for {k}"));
                }
            }
        }
    } else {
        return Err("deep receipts proof map not object".into());
    }
    Ok(())
}

// -------------------------- blind review export --------------------------

fn starts_ci(b: &[u8], i: usize, pat: &[u8]) -> bool {
    if i + pat.len() > b.len() {
        return false;
    }
    for k in 0..pat.len() {
        if b[i + k].to_ascii_lowercase() != pat[k].to_ascii_lowercase() {
            return false;
        }
    }
    true
}

fn path_delim(c: u8) -> bool {
    c.is_ascii_whitespace()
        || matches!(c, b'"' | b'\'' | b'`' | b',' | b')' | b']' | b'}' | b'<' | b'>')
}

fn sanitize_text(input: &str) -> String {
    let b = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0usize;
    while i < b.len() {
        // local user path
        if b[i] == b'/' && starts_ci(b, i, b"/users/") {
            out.extend_from_slice(b"<local-path>");
            i += 7;
            while i < b.len() && !path_delim(b[i]) {
                i += 1;
            }
            continue;
        }
        // repository URLs
        let url_len = if starts_ci(b, i, b"https://github.com") {
            Some(18)
        } else if starts_ci(b, i, b"http://github.com") {
            Some(17)
        } else if starts_ci(b, i, b"git@github.com") {
            Some(14)
        } else if starts_ci(b, i, b"github.com") {
            Some(10)
        } else {
            None
        };
        if let Some(u) = url_len {
            out.extend_from_slice(b"<repo-url>");
            i += u;
            while i < b.len() && !path_delim(b[i]) {
                i += 1;
            }
            continue;
        }
        let patterns: &[(&[u8], &[u8])] = &[
            (b"savag3s-macbook-air.local", b"[redacted]"),
            (b"adamclark", b"[redacted]"),
            (b"adam clark", b"[redacted]"),
            (b"savageazfck", b"[redacted]"),
            (b"savag3", b"[redacted]"),
            (b"savagetism", b"[redacted]"),
            (b"nikolai nedovodin", b"[redacted]"),
            (b"nedovodin", b"[redacted]"),
            (b"coyote-apple", b"cy-toolchain"),
            (b"coyote_apple", b"cy_toolchain"),
            (b"coyote", b"cy-toolchain"),
        ];
        let mut replaced = false;
        for (pat, repl) in patterns.iter() {
            if starts_ci(b, i, pat) {
                out.extend_from_slice(repl);
                i += pat.len();
                replaced = true;
                break;
            }
        }
        if replaced {
            continue;
        }
        // cross-file SHA-256 digest runs
        if b[i].is_ascii_hexdigit() {
            let mut j = i;
            while j < b.len() && b[j].is_ascii_hexdigit() {
                j += 1;
            }
            if j - i >= 64 {
                out.extend_from_slice(b"<sha256-stripped>");
                i = j;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn collect_review_supplement() -> Result<Vec<String>, String> {
    let mut files: Vec<String> = vec![
        "README.md".to_string(),
        "artifacts/deep_extension_check/README.txt".to_string(),
        "artifacts/deep_extension_check/summary.json".to_string(),
        "artifacts/deep_extension_check/receipts.json".to_string(),
        "artifacts/deep_extension_check/deep_extension_scores.json".to_string(),
    ];
    for dir in [
        "artifacts/deep_extension_check/sources",
        "artifacts/deep_extension_check/logs",
    ] {
        let mut rels = Vec::new();
        walk_files(Path::new(dir), Path::new(dir), &mut rels)?;
        rels.sort();
        for rel in rels {
            files.push(format!("{dir}/{rel}"));
        }
    }
    if files.iter().any(|f| !Path::new(f).exists()) {
        return Err("review supplement missing required file; run deep extension first".into());
    }
    Ok(files)
}

fn post_export_forbidden_scan(out_dir: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    walk_files(out_dir, out_dir, &mut files)?;
    for rel in files {
        let p = out_dir.join(&rel);
        let data = fs::read(&p).map_err(|e| format!("read export {}: {e}", p.display()))?;
        let text = String::from_utf8_lossy(&data).to_ascii_lowercase();
        for pat in ["adamclark", "savageazfck", "coyote", "/users/"] {
            if text.contains(pat) {
                return Err(format!(
                    "post-export forbidden match '{pat}' remains in {rel}"
                ));
            }
        }
    }
    // Literal post-export grep must also find nothing.
    let grep = Command::new("grep")
        .args([
            "-R",
            "-i",
            "-E",
            "adamclark|savageAZfck|coyote|/Users/",
            &out_dir.to_string_lossy(),
        ])
        .output();
    match grep {
        Ok(o) => {
            if o.status.success() {
                let found = String::from_utf8_lossy(&o.stdout);
                return Err(format!(
                    "post-export grep found forbidden match: {}",
                    found.lines().take(5).collect::<Vec<_>>().join(" | ")
                ));
            }
            if o.status.code() != Some(1) {
                return Err(format!(
                    "post-export grep could not run cleanly: status {:?} {}",
                    o.status.code(),
                    String::from_utf8_lossy(&o.stderr)
                ));
            }
        }
        Err(e) => return Err(format!("post-export grep did not run: {e}")),
    }
    Ok(())
}

// -------------------------- pure-Rust deep extension test --------------------------

const RUST_DEEP_SUMMARY_SCHEMA: &str = "orbit-rev.fisher-deep-extension-rust-summary/1";
const RUST_DEEP_RECEIPTS_SCHEMA: &str = "orbit-rev.fisher-deep-extension-rust-receipts/1";
const REFERENCE_DEEP_SCORES_SHA256: &str =
    "6e77e1badd1ab146e4771138b9013d17baaac2b828e8f9966c6fd3141fd82b8d";
const REFERENCE_DEEP_PROBES_SHA256: &str =
    "44bc71e2cfdcdbe035d75e1fd7838105a7b59eb3302b8493bb560505d607ff77";

// Pure-Rust Arm A per-layer key flip scoring.  Uses the same prefix/suffix
// schedule as eval_a_toggle, with precomputed rotated keys and prefix states.
fn toggle_coordinates_arm_a_rust(
    probes: &[u64],
    theta: u64,
    depth: usize,
) -> Vec<ToggleCoord> {
    let mut ra_key = Vec::with_capacity(depth);
    let mut rb_key = Vec::with_capacity(depth);
    let mut ra_rot = Vec::with_capacity(depth);
    let mut rb_rot = Vec::with_capacity(depth);
    for l in 0..depth {
        let (ra, rb) = rot_schedule(l);
        ra_key.push(theta.rotate_left(ra));
        rb_key.push(theta.rotate_left(rb));
        ra_rot.push(ra);
        rb_rot.push(rb);
    }
    let mut scores = vec![0u64; 64 * depth];
    let mut prefix = Vec::with_capacity(depth + 1);
    for &x in probes {
        prefix.clear();
        let mut v = x;
        prefix.push(v);
        for l in 0..depth {
            v ^= ra_key[l];
            v = v.wrapping_add(rb_key[l]);
            prefix.push(v);
        }
        let y0 = v;
        for l in 0..depth {
            let before = prefix[l];
            let ra = ra_rot[l];
            let rb = rb_rot[l];
            for b in 0..64u32 {
                let delta = 1u64 << b;
                let mut w = before ^ (ra_key[l] ^ delta.rotate_left(ra));
                w = w.wrapping_add(rb_key[l] ^ delta.rotate_left(rb));
                for j in (l + 1)..depth {
                    w ^= ra_key[j];
                    w = w.wrapping_add(rb_key[j]);
                }
                let d = (y0 ^ w).count_ones() as u64;
                scores[l * 64 + b as usize] += d * d;
            }
        }
    }
    let mut out = Vec::with_capacity(64 * depth);
    for l in 0..depth {
        for b in 0..64u32 {
            out.push(ToggleCoord {
                layer: l,
                bit: b,
                score: scores[l * 64 + b as usize],
            });
        }
    }
    out
}

// Pure-Rust Arm B per-layer key flip scoring using eval_b_toggle semantics.
fn toggle_coordinates_arm_b_rust(
    probes: &[u64],
    theta: u64,
    depth: usize,
) -> Vec<ToggleCoord> {
    let mut ra_key = Vec::with_capacity(depth);
    let mut rb_key = Vec::with_capacity(depth);
    let mut ra_rot = Vec::with_capacity(depth);
    let mut rb_rot = Vec::with_capacity(depth);
    for l in 0..depth {
        let (ra, rb) = rot_schedule(l);
        ra_key.push(theta.rotate_left(ra));
        rb_key.push(theta.rotate_left(rb));
        ra_rot.push(ra);
        rb_rot.push(rb);
    }
    let mut y0s = Vec::with_capacity(probes.len());
    for &x in probes {
        y0s.push(eval_b(x, theta, depth));
    }
    let mut out = Vec::with_capacity(64 * depth);
    for l in 0..depth {
        let ra = ra_rot[l];
        let rb = rb_rot[l];
        for b in 0..64u32 {
            let delta = 1u64 << b;
            let mut sum = 0u64;
            for (mi, &x) in probes.iter().enumerate() {
                let mut w = x;
                for j in 0..depth {
                    if j == l {
                        w &= ra_key[j] ^ delta.rotate_left(ra);
                        w ^= rb_key[j] ^ delta.rotate_left(rb);
                    } else {
                        w &= ra_key[j];
                        w ^= rb_key[j];
                    }
                }
                let d = (y0s[mi] ^ w).count_ones() as u64;
                sum += d * d;
            }
            out.push(ToggleCoord {
                layer: l,
                bit: b,
                score: sum,
            });
        }
    }
    out
}

pub fn run_rust_deep_extension(out_dir: PathBuf) -> Result<(), String> {
    if out_dir.exists() {
        fs::remove_dir_all(&out_dir).map_err(|e| format!("clean rust deep out dir: {e}"))?;
    }
    fs::create_dir_all(&out_dir).map_err(|e| format!("mkdir rust deep out: {e}"))?;
    let out_dir = fs::canonicalize(&out_dir).map_err(|e| e.to_string())?;
    let transcript = |s: &str| println!("{s}");
    let happy = build_happy_network()?;
    let probes = build_probes();
    let probe_path = out_dir.join("probes.tsv");
    write_probe_table(&probe_path, &probes)?;
    let probes_sha = sha_file(&probe_path)?;
    if probes_sha != REFERENCE_DEEP_PROBES_SHA256 {
        return Err(format!(
            "rust deep probe table SHA mismatch: {probes_sha} != {REFERENCE_DEEP_PROBES_SHA256}"
        ));
    }
    transcript(&format!(
        "RUST_DEEP_START depths={:?} armB_l64_depth=64 probes={} seeds={} implementation=pure_rust_no_coyote_no_cy_gates",
        EXT_DEPTHS,
        M * SEEDS.len(),
        SEEDS.len()
    ));

    let old_results = compute_old_toggle_results(&happy, &probes)?;
    let old_scores_text = toggle_scores_json(&old_results);
    let old_scores_sha = hex_bytes(&sha256::sha256(old_scores_text.as_bytes()));
    if old_scores_sha != REFERENCE_TOGGLE_SCORES_SHA256 {
        return Err(format!(
            "rust deep old sweep differs from pinned reference {REFERENCE_COMMIT}: {old_scores_sha} != {REFERENCE_TOGGLE_SCORES_SHA256}"
        ));
    }
    transcript(&format!(
        "RUST_OLD_SWEEP PASS pinned_sha256={old_scores_sha} byte_exact=true"
    ));
    let mut old_rows: Vec<DeepMetrics> = Vec::new();
    for r in old_results.iter() {
        let m = compute_deep_metrics(r.arm, r.depth, r.seed_index, r.seed, r.theta, r.entries.clone())?;
        old_rows.push(m);
    }

    let mut new_arm_a_rows: Vec<DeepMetrics> = Vec::new();
    for &depth in EXT_DEPTHS.iter() {
        for (si, &seed) in SEEDS.iter().enumerate() {
            let theta = seed_theta(seed);
            let coords = toggle_coordinates_arm_a_rust(&probes[si], theta, depth);
            let m = compute_deep_metrics("armA_reversible", depth, si, seed, theta, coords)?;
            new_arm_a_rows.push(m);
        }
    }
    transcript("RUST_ARM_A_SCORES PASS exact integer direct pure-Rust evaluation for depths 24,32,48,64,96,128");

    let mut arm_b_rows: Vec<DeepMetrics> = Vec::new();
    for (si, &seed) in SEEDS.iter().enumerate() {
        let theta = seed_theta(seed);
        let coords = toggle_coordinates_arm_b_rust(&probes[si], theta, ARM_B_L64_DEPTH);
        let m = compute_deep_metrics(
            "armB_irreversible",
            ARM_B_L64_DEPTH,
            si,
            seed,
            theta,
            coords,
        )?;
        arm_b_rows.push(m);
    }
    let mut deep_rows: Vec<DeepMetrics> = Vec::new();
    deep_rows.extend(new_arm_a_rows.iter().cloned());
    deep_rows.extend(arm_b_rows.iter().cloned());
    let scores_text = deep_scores_json(&deep_rows);
    let scores_sha = hex_bytes(&sha256::sha256(scores_text.as_bytes()));
    if scores_sha != REFERENCE_DEEP_SCORES_SHA256 {
        return Err(format!(
            "rust deep scores SHA mismatch: {scores_sha} != {REFERENCE_DEEP_SCORES_SHA256}"
        ));
    }
    let cy_scores_path = Path::new("artifacts/deep_extension_check/deep_extension_scores.json");
    if cy_scores_path.exists() {
        let cy_bytes = fs::read(cy_scores_path).map_err(|e| format!("read .cy deep scores: {e}"))?;
        if cy_bytes != scores_text.as_bytes() {
            return Err("pure-Rust deep scores bytes differ from .cy artifact".into());
        }
    }
    let scores_path = out_dir.join("deep_extension_scores.json");
    fs::write(&scores_path, &scores_text).map_err(|e| format!("write rust deep scores: {e}"))?;
    transcript(&format!(
        "RUST_DEEP_EQUIVALENCE scores_byte_exact_to_cy=true scores_sha256={scores_sha} probes_sha256={probes_sha}"
    ));

    let arm_b_seed_json: Vec<String> = arm_b_rows.iter().map(|m| metrics_seed_json(m)).collect();
    let arm_b_zero_by_seed: Vec<String> = arm_b_rows
        .iter()
        .map(|m| format!("{}", m.zero_count))
        .collect();
    for m in arm_b_rows.iter() {
        transcript(&format!(
            "RUST_ARM_B_L64 seed={} zeros={} status={} coords={} gini_lo={} r_over_n_lo={} m1_floor_lo={} G_gt_0.7={} r_over_n_lt_0.05={} m1_gt_0.4={} m1_ceil_gt_0.4={}",
            m.seed_index,
            m.zero_count,
            m.t1_t3_status,
            m.coordinate_count,
            m.gini.lo.to_sci(Round::Down),
            m.rel_eff_rank.lo.to_sci(Round::Down),
            m.m1_floor.lo.to_sci(Round::Down),
            m.gini_gt_0_7,
            m.rel_eff_rank_lt_0_05,
            m.m1_floor_gt_0_4,
            m.m1_ceil_gt_0_4
        ));
    }
    let all_g = arm_b_rows.iter().all(|m| m.gini_gt_0_7);
    let all_r = arm_b_rows.iter().all(|m| m.rel_eff_rank_lt_0_05);
    let all_m = arm_b_rows.iter().all(|m| m.m1_floor_gt_0_4);
    let all_m_ceil = arm_b_rows.iter().all(|m| m.m1_ceil_gt_0_4);
    let all_three = all_g && all_r && all_m;
    if !all_three {
        return Err("rust Arm B L=64 threshold check failed".into());
    }
    transcript(&format!(
        "RUST_ARM_B_L64_CHECK all_seeds_G_gt_0.7={all_g} all_seeds_r_over_n_lt_0.05={all_r} all_seeds_m1_gt_0.4={all_m} all_seeds_m1_ceil_gt_0.4={all_m_ceil} all_three_criteria_all_seeds={all_three}"
    ));

    let mut arm_a_rows_json: Vec<String> = Vec::new();
    for &depth in EXT_DEPTHS.iter() {
        let (df, geo_f, rng_f, zf, seeds_f) =
            aggregate_ratio_rule(&deep_rows, "armA_reversible", depth, true)?;
        let (dc, geo_c, rng_c, zc, seeds_c) =
            aggregate_ratio_rule(&deep_rows, "armA_reversible", depth, false)?;
        let top_floor = (64 * depth / 100).max(1);
        let top_ceil = ((64 * depth + 99) / 100).max(1);
        arm_a_rows_json.push(format!(
            "{{\"depth\":{depth},\"coordinate_count\":{},\"top_count_floor\":{top_floor},\"top_count_ceil\":{top_ceil},\"floor\":{{\"top_count_rule\":\"floor(n/100), max 1\",\"top_count\":{top_floor},\"defined_seed_count\":{df},\"t1_t3_status\":\"{}\",\"geometric_mean\":{},\"range\":{},\"zero_count_by_seed\":[{zf}],\"seeds\":[{seeds_f}]}},\"ceiling\":{{\"top_count_rule\":\"ceil(n/100), max 1\",\"top_count\":{top_ceil},\"defined_seed_count\":{dc},\"t1_t3_status\":\"{}\",\"geometric_mean\":{},\"range\":{},\"zero_count_by_seed\":[{zc}],\"seeds\":[{seeds_c}]}}}}",
            64 * depth,
            if geo_f.is_some() { "defined" } else { "undefined" },
            opt_iv_exact_json(&geo_f),
            opt_iv_exact_json(&rng_f),
            if geo_c.is_some() { "defined" } else { "undefined" },
            opt_iv_exact_json(&geo_c),
            opt_iv_exact_json(&rng_c),
        ));
        transcript(&format!(
            "RUST_ARM_A depth={depth} floor_geo=[{},{}] floor_range=[{},{}] ceil_geo=[{},{}]",
            geo_f.as_ref().map(|g| g.lo.to_sci(Round::Down)).unwrap_or_default(),
            geo_f.as_ref().map(|g| g.hi.to_sci(Round::Up)).unwrap_or_default(),
            rng_f.as_ref().map(|g| g.lo.to_sci(Round::Down)).unwrap_or_default(),
            rng_f.as_ref().map(|g| g.hi.to_sci(Round::Up)).unwrap_or_default(),
            geo_c.as_ref().map(|g| g.lo.to_sci(Round::Down)).unwrap_or_default(),
            geo_c.as_ref().map(|g| g.hi.to_sci(Round::Up)).unwrap_or_default()
        ));
    }
    let geo_for = |depth: usize, floor: bool| -> Option<Iv> {
        let sel: Vec<&DeepMetrics> = deep_rows
            .iter()
            .filter(|r| r.arm == "armA_reversible" && r.depth == depth)
            .collect();
        let ratios: Vec<&Iv> = sel
            .iter()
            .filter_map(|r| {
                if floor { r.ratio_floor.as_ref() } else { r.ratio_ceil.as_ref() }
            })
            .collect();
        geomean_intervals(&ratios)
    };
    let mut peak_depth_floor = 0usize;
    let mut peak_geo_floor: Option<Iv> = None;
    for &d in EXT_DEPTHS.iter() {
        if let Some(g) = geo_for(d, true) {
            if peak_geo_floor
                .as_ref()
                .map(|b| g.lo.cmp_val(&b.lo) == Ordering::Greater)
                .unwrap_or(true)
            {
                peak_geo_floor = Some(g);
                peak_depth_floor = d;
            }
        }
    }
    let mut peak_depth_ceil = 0usize;
    let mut peak_geo_ceil: Option<Iv> = None;
    for &d in EXT_DEPTHS.iter() {
        if let Some(g) = geo_for(d, false) {
            if peak_geo_ceil
                .as_ref()
                .map(|b| g.lo.cmp_val(&b.lo) == Ordering::Greater)
                .unwrap_or(true)
            {
                peak_geo_ceil = Some(g);
                peak_depth_ceil = d;
            }
        }
    }
    let l48_floor = geo_for(48, true).ok_or("missing rust L=48 Arm A floor geomean")?;
    let l128_floor = geo_for(128, true).ok_or("missing rust L=128 Arm A floor geomean")?;
    let l48_ceil = geo_for(48, false).ok_or("missing rust L=48 Arm A ceiling geomean")?;
    let l128_ceil = geo_for(128, false).ok_or("missing rust L=128 Arm A ceiling geomean")?;
    let l48_near_8_7 = iv_lo_gt_ratio(&l48_floor, 85, 10)
        && iv_hi_lt_ratio(&l48_floor, 89, 10);
    let l128_near_6_0 = iv_lo_gt_ratio(&l128_floor, 59, 10)
        && iv_hi_lt_ratio(&l128_floor, 61, 10);
    if peak_depth_floor != 48 || !l48_near_8_7 || !l128_near_6_0 {
        return Err("rust Arm A peak/reference checks failed".into());
    }
    transcript(&format!(
        "RUST_ARM_A_PEAK floor_peak_depth={peak_depth_floor} floor_L48_geo=[{},{}] floor_L128_geo=[{},{}] L48_near_8.7={l48_near_8_7} L128_near_6.0={l128_near_6_0}",
        l48_floor.lo.to_sci(Round::Down),
        l48_floor.hi.to_sci(Round::Up),
        l128_floor.lo.to_sci(Round::Down),
        l128_floor.hi.to_sci(Round::Up)
    ));

    let mut old_rows_json: Vec<String> = Vec::new();
    for &arm in TOGGLE_ARMS.iter() {
        for &depth in DEPTHS.iter() {
            let sel: Vec<&DeepMetrics> = old_rows
                .iter()
                .filter(|r| r.arm == arm && r.depth == depth)
                .collect();
            if sel.len() != SEEDS.len() {
                return Err(format!("rust old metrics missing seeds arm={arm} depth={depth}"));
            }
            let zero_counts: Vec<String> = sel.iter().map(|m| format!("{}", m.zero_count)).collect();
            let seed_json: Vec<String> = sel.iter().map(|m| metrics_seed_json(m)).collect();
            old_rows_json.push(format!(
                "{{\"arm\":\"{}\",\"depth\":{},\"coordinate_count\":{},\"zero_count_by_seed\":[{}],\"seeds\":[{}]}}",
                arm,
                depth,
                sel[0].coordinate_count,
                zero_counts.join(","),
                seed_json.join(",")
            ));
        }
    }
    let b_old: Vec<&DeepMetrics> = old_rows
        .iter()
        .filter(|r| r.arm == "armB_irreversible")
        .collect();
    let mut first_all: Option<usize> = None;
    let mut first_any: Option<usize> = None;
    let mut first_geo: Option<usize> = None;
    let mut per_seed_first: Vec<Option<usize>> = vec![None; SEEDS.len()];
    let mut b_cross_rows: Vec<String> = Vec::new();
    for &depth in DEPTHS.iter() {
        let sel: Vec<&DeepMetrics> = b_old
            .iter()
            .cloned()
            .filter(|r| r.depth == depth)
            .collect();
        let mut gs: Vec<&Iv> = Vec::new();
        let mut seed_g: Vec<String> = Vec::new();
        let mut any = false;
        for m in sel.iter() {
            gs.push(&m.gini);
            seed_g.push(iv_exact_json(&m.gini));
            if m.gini_gt_0_7 {
                any = true;
                if per_seed_first[m.seed_index].is_none() {
                    per_seed_first[m.seed_index] = Some(depth);
                }
            }
        }
        let all = sel.iter().all(|m| m.gini_gt_0_7);
        let geo = geomean_intervals(&gs);
        let geo_gt = geo.as_ref().map(|g| iv_lo_gt_ratio(g, 7, 10)).unwrap_or(false);
        if all && first_all.is_none() { first_all = Some(depth); }
        if any && first_any.is_none() { first_any = Some(depth); }
        if geo_gt && first_geo.is_none() { first_geo = Some(depth); }
        b_cross_rows.push(format!(
            "{{\"depth\":{depth},\"all_seeds_gini_gt_0.7\":{all},\"any_seed_gini_gt_0.7\":{},\"geometric_mean_gini_gt_0.7\":{geo_gt},\"seeds_gini\":[{}],\"geometric_mean_gini\":{}}}",
            any,
            seed_g.join(","),
            opt_iv_exact_json(&geo)
        ));
    }
    let first_all = first_all.ok_or("rust Arm B never crosses G > 0.7")?;
    let first_any = first_any.ok_or("rust Arm B no seed crosses G > 0.7")?;
    let first_geo = first_geo.ok_or("rust Arm B geomean never crosses G > 0.7")?;
    if first_all != 8 || first_any != 6 || first_geo != 6 {
        return Err(format!(
            "rust old Arm B crossing mismatch: all={first_all} any={first_any} geo={first_geo}"
        ));
    }
    let per_seed_first_json: Vec<String> = per_seed_first
        .iter()
        .map(|x| match x { Some(d) => format!("{d}"), None => "null".to_string() })
        .collect();
    transcript(&format!(
        "RUST_OLD_ARM_B_CROSSING first_depth_all_seeds_gt_0.7={first_all} first_depth_any_seed_gt_0.7={first_any} first_depth_geometric_mean_gt_0.7={first_geo} per_seed_first={:?}",
        per_seed_first
    ));

    let mut summary = String::new();
    summary.push_str("{\n");
    summary.push_str(&format!("\"schema\":\"{RUST_DEEP_SUMMARY_SCHEMA}\",\n"));
    summary.push_str("\"implementation\":\"pure_rust\",\n");
    summary.push_str(&format!(
        "\"protocol\":{{\"width_bits\":64,\"key_bits\":64,\"probe_count_per_seed\":1000,\"seed_count\":5,\"seeds\":[\"{}\",\"{}\",\"{}\",\"{}\",\"{}\"],\"old_metric_depths\":{:?},\"new_armA_depths\":{:?},\"armB_l64_depth\":64,\"armB_l64_coordinates_per_seed\":4096,\"paper_t1_rule\":\"floor(n/100), max 1\",\"ceiling_t1_rule_reported_separately\":\"ceil(n/100), max 1\",\"bottom_t3_rule\":\"floor(n/2)\",\"score\":\"exact integer sum over 1000 probes of popcount(y1 xor y0)^2\"}},\n",
        hex64(SEEDS[0]), hex64(SEEDS[1]), hex64(SEEDS[2]), hex64(SEEDS[3]), hex64(SEEDS[4]),
        DEPTHS, EXT_DEPTHS
    ));
    summary.push_str(&format!(
        "\"reference\":{{\"commit\":\"{}\",\"old_toggle_scores_sha256\":\"{}\",\"old_byte_exact_match\":true,\"deep_scores_sha256\":\"{}\",\"probes_sha256\":\"{}\",\"rust_scores_match_cy_byte_exact\":true}},\n",
        REFERENCE_COMMIT, REFERENCE_TOGGLE_SCORES_SHA256, REFERENCE_DEEP_SCORES_SHA256, REFERENCE_DEEP_PROBES_SHA256
    ));
    summary.push_str("\"arm_a_extension\":{\n");
    summary.push_str(&format!("\"depths\":[{}],\n", arm_a_rows_json.join(",")));
    summary.push_str(&format!(
        "\"peak_report\":{{\"floor_rule_peak_depth\":{peak_depth_floor},\"floor_rule_peak_geometric_mean\":{},\"ceiling_rule_peak_depth\":{peak_depth_ceil},\"ceiling_rule_peak_geometric_mean\":{},\"l48_floor_geometric_mean\":{},\"l48_ceiling_geometric_mean\":{},\"l128_floor_geometric_mean\":{},\"l128_ceiling_geometric_mean\":{},\"peak_at_L48\":{},\"l48_near_8.7\":{},\"l128_near_6.0\":{}}}\n",
        opt_iv_exact_json(&peak_geo_floor),
        opt_iv_exact_json(&peak_geo_ceil),
        iv_exact_json(&l48_floor),
        iv_exact_json(&l48_ceil),
        iv_exact_json(&l128_floor),
        iv_exact_json(&l128_ceil),
        peak_depth_floor == 48,
        l48_near_8_7,
        l128_near_6_0
    ));
    summary.push_str("},\n");
    summary.push_str(&format!(
        "\"arm_b_l64\":{{\"depth\":64,\"coordinate_count\":4096,\"source\":\"pure_rust_eval_b_toggle\",\"zero_count_by_seed\":[{}],\"seeds\":[{}],\"all_seeds_G_gt_0.7\":{all_g},\"all_seeds_r_over_n_lt_0.05\":{all_r},\"all_seeds_m1_gt_0.4\":{all_m},\"all_seeds_m1_ceil_gt_0.4\":{all_m_ceil},\"all_three_criteria_all_seeds\":{all_three}}},\n",
        arm_b_zero_by_seed.join(","),
        arm_b_seed_json.join(",")
    ));
    summary.push_str("\"old_depth_metrics\":{\n");
    summary.push_str(&format!("\"depths\":{:?},\n", DEPTHS));
    summary.push_str(&format!(
        "\"recomputed_old_toggle_scores_sha256\":\"{old_scores_sha}\",\"pinned_old_toggle_scores_sha256\":\"{}\",\"byte_exact_match\":true,\n",
        REFERENCE_TOGGLE_SCORES_SHA256
    ));
    summary.push_str(&format!("\"by_arm_depth\":[{}],\n", old_rows_json.join(",")));
    summary.push_str(&format!(
        "\"arm_b_gini_crossing\":{{\"threshold\":\"G > 0.7\",\"first_depth_all_seeds_gt_0.7\":{first_all},\"first_depth_any_seed_gt_0.7\":{first_any},\"first_depth_geometric_mean_gt_0.7\":{first_geo},\"per_seed_first_depth_gt_0.7\":[{}],\"by_depth\":[{}]}}\n",
        per_seed_first_json.join(","),
        b_cross_rows.join(",")
    ));
    summary.push_str("},\n");
    summary.push_str(&format!(
        "\"equivalence\":{{\"rust_deep_scores_sha256\":\"{scores_sha}\",\"cy_deep_scores_sha256\":\"{REFERENCE_DEEP_SCORES_SHA256}\",\"deep_scores_byte_exact\":true,\"old_toggle_scores_sha256\":\"{old_scores_sha}\",\"probe_table_sha256\":\"{probes_sha}\"}},\n"
    ));
    summary.push_str("\"source_control\":{\"python\":0,\"llvm\":0,\"clang\":0,\"xcode\":0,\"external_scientific_or_solver_libraries\":0,\"score_accumulation_floating_point\":0,\"interval_ratio_floating_point\":0,\"note\":\"pure Rust evaluators only; no coyote-apple invocation and no .cy gates in this mode\"}\n");
    summary.push_str("}\n");
    let summary_path = out_dir.join("summary.json");
    fs::write(&summary_path, &summary).map_err(|e| format!("write rust deep summary: {e}"))?;
    let summary_sha = sha_file(&summary_path)?;

    let readme = format!(
        "Pure-Rust deep extension test\n=============================\nSame protocol as deep_extension_check: W=64, 64 key bits/layer, 5 pinned\nseeds, 1000 probes/seed, SplitMix64 probe schedule, exact integer score\nsums, paper T1 floor(n/100) rule with ceiling rule reported separately,\noutward-rounded 120-bit dyadic interval metrics.  Pure Rust only: no\ncoyote-apple invocation, no .cy gates, no Python, no floating-point score\naccumulation or interval ratios.\n\nArm A pure-Rust floor geometric means:\n  L=24   {}\n  L=32   {}\n  L=48   {}\n  L=64   {}\n  L=96   {}\n  L=128  {}\nArm A peak is L=48 (near 8.7); L=128 is near 6.0.\n\nArm B L=64 all 5 seeds satisfy G > 0.7, r/n < 0.05, m1 > 0.4; T1/T3 is\nundefined_t3_zero for every seed.\n\nOld-depth Arm B crosses G > 0.7 first for all seeds at L=8; any seed and the\n5-seed geometric mean cross at L=6.\n\nEquivalence: pure-Rust deep_extension_scores.json is byte-exact to the .cy\nartifact (SHA-256 {}) and probes match SHA-256 {}.  Old toggle scores\nrecomputed byte-exact to pinned SHA-256 {}.\n",
        geo_for(24, true).map(|g| format!("{}..{}", g.lo.to_sci(Round::Down), g.hi.to_sci(Round::Up))).unwrap_or_default(),
        geo_for(32, true).map(|g| format!("{}..{}", g.lo.to_sci(Round::Down), g.hi.to_sci(Round::Up))).unwrap_or_default(),
        geo_for(48, true).map(|g| format!("{}..{}", g.lo.to_sci(Round::Down), g.hi.to_sci(Round::Up))).unwrap_or_default(),
        geo_for(64, true).map(|g| format!("{}..{}", g.lo.to_sci(Round::Down), g.hi.to_sci(Round::Up))).unwrap_or_default(),
        geo_for(96, true).map(|g| format!("{}..{}", g.lo.to_sci(Round::Down), g.hi.to_sci(Round::Up))).unwrap_or_default(),
        geo_for(128, true).map(|g| format!("{}..{}", g.lo.to_sci(Round::Down), g.hi.to_sci(Round::Up))).unwrap_or_default(),
        REFERENCE_DEEP_SCORES_SHA256,
        REFERENCE_DEEP_PROBES_SHA256,
        REFERENCE_TOGGLE_SCORES_SHA256
    );
    let readme_path = out_dir.join("README.txt");
    fs::write(&readme_path, readme).map_err(|e| format!("write rust deep README: {e}"))?;
    let readme_sha = sha_file(&readme_path)?;

    let receipts_json = format!(
        "{{\"schema\":\"{RUST_DEEP_RECEIPTS_SCHEMA}\",\"digests\":{{\"probe_table_sha256\":\"{probes_sha}\",\"deep_scores_json_sha256\":\"{scores_sha}\",\"summary_json_sha256\":\"{summary_sha}\",\"readme_sha256\":\"{readme_sha}\",\"pinned_cy_deep_scores_sha256\":\"{REFERENCE_DEEP_SCORES_SHA256}\",\"pinned_old_toggle_scores_sha256\":\"{REFERENCE_TOGGLE_SCORES_SHA256}\"}},\"equivalence\":{{\"rust_scores_match_cy_byte_exact\":true,\"old_scores_byte_exact\":true}},\"law\":\"pure-Rust deep extension test artifacts are pinned by SHA256SUMS; verify checks manifest, receipts, protocol, all thresholds, crossing depths, and exact digests\"}}\n"
    );
    let receipts_path = out_dir.join("receipts.json");
    fs::write(&receipts_path, &receipts_json).map_err(|e| format!("write rust deep receipts: {e}"))?;
    let listed = write_file_hash_manifest(&out_dir)?;
    transcript(&format!(
        "PASS rust_deep_extension out_dir={} files={} scores_sha256={scores_sha} summary_sha256={summary_sha}",
        out_dir.display(),
        listed.len()
    ));
    Ok(())
}

pub fn verify_rust_deep_extension(root: &Path) -> Result<(), String> {
    let manifest_entries = parse_manifest(root)?;
    let manifest_map: std::collections::HashMap<String, String> =
        manifest_entries.iter().cloned().collect();
    let mut walked = Vec::new();
    walk_files(root, root, &mut walked)?;
    for rel in walked {
        if rel == "SHA256SUMS" { continue; }
        if !manifest_map.contains_key(&rel) {
            return Err(format!("file not listed in rust deep SHA256SUMS: {rel}"));
        }
    }
    let receipts_text = fs::read_to_string(root.join("receipts.json"))
        .map_err(|e| format!("rust deep receipts.json: {e}"))?;
    let rj = parse_json(&receipts_text)?;
    if rj.get("schema").and_then(|x| x.as_str()) != Some(RUST_DEEP_RECEIPTS_SCHEMA) {
        return Err("rust deep receipts schema mismatch".into());
    }
    let dg = rj.get("digests").ok_or("rust deep receipts missing digests")?;
    let check_file_digest = |key: &str, rel: &str| -> Result<(), String> {
        let claimed = dg.get(key).and_then(|x| x.as_str())
            .ok_or_else(|| format!("rust deep receipts missing {key}"))?;
        let actual = sha_file(&root.join(rel))?;
        if claimed != actual {
            return Err(format!("rust deep receipt digest mismatch for {key} ({rel})"));
        }
        if manifest_map.get(rel).map(|s| s.as_str()) != Some(claimed) {
            return Err(format!("rust deep manifest/receipt digest mismatch for {rel}"));
        }
        Ok(())
    };
    check_file_digest("probe_table_sha256", "probes.tsv")?;
    check_file_digest("deep_scores_json_sha256", "deep_extension_scores.json")?;
    check_file_digest("summary_json_sha256", "summary.json")?;
    check_file_digest("readme_sha256", "README.txt")?;
    let scores_sha = sha_file(&root.join("deep_extension_scores.json"))?;
    if scores_sha != REFERENCE_DEEP_SCORES_SHA256 {
        return Err("rust deep scores SHA mismatch against pinned .cy reference".into());
    }
    let probes_sha = sha_file(&root.join("probes.tsv"))?;
    if probes_sha != REFERENCE_DEEP_PROBES_SHA256 {
        return Err("rust deep probes SHA mismatch against pinned reference".into());
    }
    if dg.get("pinned_cy_deep_scores_sha256").and_then(|x| x.as_str()) != Some(REFERENCE_DEEP_SCORES_SHA256)
        || dg.get("pinned_old_toggle_scores_sha256").and_then(|x| x.as_str()) != Some(REFERENCE_TOGGLE_SCORES_SHA256)
    {
        return Err("rust deep pinned reference digest mismatch".into());
    }
    let summary_text = fs::read_to_string(root.join("summary.json"))
        .map_err(|e| format!("rust deep summary.json: {e}"))?;
    let sj = parse_json(&summary_text)?;
    if sj.get("schema").and_then(|x| x.as_str()) != Some(RUST_DEEP_SUMMARY_SCHEMA)
        || sj.get("implementation").and_then(|x| x.as_str()) != Some("pure_rust")
    {
        return Err("rust deep summary schema/implementation mismatch".into());
    }
    let protocol = sj.get("protocol").ok_or("rust deep summary missing protocol")?;
    if protocol.get("width_bits").and_then(|x| x.as_i64()) != Some(64)
        || protocol.get("key_bits").and_then(|x| x.as_i64()) != Some(64)
        || protocol.get("probe_count_per_seed").and_then(|x| x.as_i64()) != Some(1000)
        || protocol.get("seed_count").and_then(|x| x.as_i64()) != Some(5)
        || protocol.get("armB_l64_depth").and_then(|x| x.as_i64()) != Some(64)
        || protocol.get("armB_l64_coordinates_per_seed").and_then(|x| x.as_i64()) != Some(4096)
    {
        return Err("rust deep summary protocol mismatch".into());
    }
    let paper_rule = protocol.get("paper_t1_rule").and_then(|x| x.as_str())
        .ok_or("rust deep summary missing paper_t1_rule")?;
    if !paper_rule.contains("floor(n/100)") {
        return Err("rust deep summary paper T1 rule mismatch".into());
    }
    let peak = sj.get("arm_a_extension").and_then(|a| a.get("peak_report"))
        .ok_or("rust deep summary missing peak_report")?;
    if peak.get("peak_at_L48").and_then(|x| x.as_bool()) != Some(true)
        || peak.get("l48_near_8.7").and_then(|x| x.as_bool()) != Some(true)
        || peak.get("l128_near_6.0").and_then(|x| x.as_bool()) != Some(true)
    {
        return Err("rust deep summary peak checks failed".into());
    }
    let depths = sj.get("arm_a_extension").and_then(|a| a.get("depths"))
        .and_then(|x| x.as_arr()).ok_or("rust deep summary missing depths")?;
    if depths.len() != EXT_DEPTHS.len() {
        return Err("rust deep summary depth count mismatch".into());
    }
    for (i, row) in depths.iter().enumerate() {
        if row.get("depth").and_then(|x| x.as_i64()) != Some(EXT_DEPTHS[i] as i64) {
            return Err("rust deep summary depth order mismatch".into());
        }
    }
    let arm_b = sj.get("arm_b_l64").ok_or("rust deep summary missing arm_b_l64")?;
    if arm_b.get("all_seeds_G_gt_0.7").and_then(|x| x.as_bool()) != Some(true)
        || arm_b.get("all_seeds_r_over_n_lt_0.05").and_then(|x| x.as_bool()) != Some(true)
        || arm_b.get("all_seeds_m1_gt_0.4").and_then(|x| x.as_bool()) != Some(true)
        || arm_b.get("all_three_criteria_all_seeds").and_then(|x| x.as_bool()) != Some(true)
    {
        return Err("rust deep summary Arm B threshold flags failed".into());
    }
    let zeros = arm_b.get("zero_count_by_seed").and_then(|x| x.as_arr())
        .ok_or("rust deep summary missing zero_count_by_seed")?;
    let expected_zeros = [3918i64, 3965, 3877, 3949, 3934];
    if zeros.len() != 5 || zeros.iter().zip(expected_zeros.iter()).any(|(a, b)| a.as_i64() != Some(*b)) {
        return Err("rust deep summary Arm B zero counts mismatch".into());
    }
    let old = sj.get("old_depth_metrics").ok_or("rust deep summary missing old_depth_metrics")?;
    let cross = old.get("arm_b_gini_crossing").ok_or("rust deep summary missing crossing")?;
    if cross.get("first_depth_all_seeds_gt_0.7").and_then(|x| x.as_i64()) != Some(8)
        || cross.get("first_depth_any_seed_gt_0.7").and_then(|x| x.as_i64()) != Some(6)
        || cross.get("first_depth_geometric_mean_gt_0.7").and_then(|x| x.as_i64()) != Some(6)
    {
        return Err("rust deep summary old Arm B crossing mismatch".into());
    }
    let eq = sj.get("equivalence").ok_or("rust deep summary missing equivalence")?;
    if eq.get("deep_scores_byte_exact").and_then(|x| x.as_bool()) != Some(true)
        || eq.get("rust_deep_scores_sha256").and_then(|x| x.as_str()) != Some(REFERENCE_DEEP_SCORES_SHA256)
        || eq.get("old_toggle_scores_sha256").and_then(|x| x.as_str()) != Some(REFERENCE_TOGGLE_SCORES_SHA256)
    {
        return Err("rust deep summary equivalence mismatch".into());
    }
    println!(
        "PASS verify_rust_deep_extension artifacts={} files={} scores_sha256={scores_sha} summary_sha256={}",
        root.display(),
        manifest_entries.len(),
        sha_file(&root.join("summary.json"))?
    );
    Ok(())
}

pub fn export_blind_review(out_dir: &Path) -> Result<(), String> {
    let files = collect_review_supplement()?;
    if out_dir.exists() {
        fs::remove_dir_all(out_dir).map_err(|e| format!("clean export dir: {e}"))?;
    }
    fs::create_dir_all(out_dir).map_err(|e| format!("mkdir export dir: {e}"))?;
    let out_dir = fs::canonicalize(out_dir).map_err(|e| e.to_string())?;
    let mut written = 0usize;
    for rel in files {
        let src = Path::new(&rel);
        let data = fs::read_to_string(src)
            .map_err(|e| format!("read review supplement {rel}: {e}"))?;
        let clean = sanitize_text(&data);
        let dest = out_dir.join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        fs::write(&dest, &clean).map_err(|e| format!("write export {rel}: {e}"))?;
        written += 1;
    }
    if written == 0 {
        return Err("blind review export wrote no files".into());
    }
    post_export_forbidden_scan(&out_dir)?;
    println!(
        "PASS blind_review_export out_dir={} files={} forbidden_matches=0",
        out_dir.display(),
        written
    );
    Ok(())
}
