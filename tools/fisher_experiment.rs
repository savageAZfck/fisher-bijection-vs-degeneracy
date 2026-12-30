// fisher_experiment.rs - fail-closed Fisher diagonals for matched Bijection vs
// Degeneracy stacks (Arm A reversible .cy, Arm B irreversible, Arm C HaPPY).
//
// Pure Rust + coyote-apple.  No Python, no LLVM, no Clang, no Xcode, no MLX,
// no CoreML, no MPS, no Accelerate, no external crates.  The standalone C11
// checker binary is the prebuilt tools/verify_proof_c11 (source pinned at
// tools/verify_proof.c) so no C compiler is invoked during the experiment.

#![allow(dead_code)]

mod dyadic;
mod sha256;
mod deep_extension;

use dyadic::*;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const W: usize = 64;
const P: usize = 64;
const M: usize = 1000;
const DEPTHS: [usize; 8] = [2, 3, 4, 6, 8, 12, 16, 20];
const SEEDS: [u64; 5] = [
    0x123456789abcdef0,
    0x0fedcba987654321,
    0xdeadbeefcafebabe,
    0x1111222233334444,
    0x5555aaaacccc9999,
];
const THRESHOLD: i128 = 100;
const TOPOLOGY: &str = "happy_star_patch_central_plus_5_leaves";

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn hex64(x: u64) -> String {
    format!("0x{:016x}", x)
}

fn hex_bytes(bytes: &[u8]) -> String {
    let mut s = String::new();
    for b in bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn sha_file(path: &Path) -> Result<String, String> {
    let data = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    Ok(hex_bytes(&sha256::sha256(&data)))
}

fn json_escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn rot_schedule(layer: usize) -> (u32, u32) {
    let ra = (((7 + 7 * layer) % 63) + 1) as u32;
    let rb = (((13 + 11 * layer) % 63) + 1) as u32;
    (ra, rb)
}

fn eval_a(mut v: u64, theta: u64, steps: usize) -> u64 {
    for l in 0..steps {
        let (ra, rb) = rot_schedule(l);
        v ^= theta.rotate_left(ra);
        v = v.wrapping_add(theta.rotate_left(rb));
    }
    v
}

fn eval_b(mut v: u64, theta: u64, steps: usize) -> u64 {
    for l in 0..steps {
        let (ra, rb) = rot_schedule(l);
        v &= theta.rotate_left(ra);
        v ^= theta.rotate_left(rb);
    }
    v
}

// Per-layer key flip evaluation: all layers use the baseline theta except
// exactly one layer l, where key bit b is toggled (theta xor (1<<b)).
fn eval_a_toggle(mut v: u64, theta: u64, steps: usize, pert_layer: usize, pert_bit: u32) -> u64 {
    let delta = 1u64 << pert_bit;
    for l in 0..steps {
        let th = if l == pert_layer { theta ^ delta } else { theta };
        let (ra, rb) = rot_schedule(l);
        v ^= th.rotate_left(ra);
        v = v.wrapping_add(th.rotate_left(rb));
    }
    v
}

fn eval_b_toggle(mut v: u64, theta: u64, steps: usize, pert_layer: usize, pert_bit: u32) -> u64 {
    let delta = 1u64 << pert_bit;
    for l in 0..steps {
        let th = if l == pert_layer { theta ^ delta } else { theta };
        let (ra, rb) = rot_schedule(l);
        v &= th.rotate_left(ra);
        v ^= th.rotate_left(rb);
    }
    v
}

// -------------------------- minimal JSON parser --------------------------

#[derive(Clone, Debug)]
enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    fn get(&self, k: &str) -> Option<&J> {
        if let J::Obj(v) = self {
            for (kk, vv) in v {
                if kk == k {
                    return Some(vv);
                }
            }
        }
        None
    }
    fn as_str(&self) -> Option<&str> {
        if let J::Str(s) = self { Some(s) } else { None }
    }
    fn as_f64(&self) -> Option<f64> {
        if let J::Num(x) = self { Some(*x) } else { None }
    }
    fn as_i64(&self) -> Option<i64> {
        self.as_f64().map(|x| x as i64)
    }
    fn as_bool(&self) -> Option<bool> {
        if let J::Bool(b) = self { Some(*b) } else { None }
    }
    fn as_arr(&self) -> Option<&Vec<J>> {
        if let J::Arr(a) = self { Some(a) } else { None }
    }
}

struct JParser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> JParser<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && (self.b[self.i] as char).is_whitespace() {
            self.i += 1;
        }
    }
    fn parse(&mut self) -> Result<J, String> {
        self.ws();
        if self.i >= self.b.len() {
            return Err("unexpected JSON end".into());
        }
        match self.b[self.i] {
            b'{' => {
                self.i += 1;
                let mut v = Vec::new();
                self.ws();
                if self.i < self.b.len() && self.b[self.i] == b'}' {
                    self.i += 1;
                    return Ok(J::Obj(v));
                }
                loop {
                    self.ws();
                    let k = match self.parse()? {
                        J::Str(s) => s,
                        _ => return Err("JSON object key not string".into()),
                    };
                    self.ws();
                    if self.i >= self.b.len() || self.b[self.i] != b':' {
                        return Err("JSON expected ':'".into());
                    }
                    self.i += 1;
                    let val = self.parse()?;
                    v.push((k, val));
                    self.ws();
                    if self.i >= self.b.len() {
                        return Err("JSON object unterminated".into());
                    }
                    if self.b[self.i] == b',' {
                        self.i += 1;
                        continue;
                    }
                    if self.b[self.i] == b'}' {
                        self.i += 1;
                        break;
                    }
                    return Err("JSON expected ',' or '}'".into());
                }
                Ok(J::Obj(v))
            }
            b'[' => {
                self.i += 1;
                let mut a = Vec::new();
                self.ws();
                if self.i < self.b.len() && self.b[self.i] == b']' {
                    self.i += 1;
                    return Ok(J::Arr(a));
                }
                loop {
                    let val = self.parse()?;
                    a.push(val);
                    self.ws();
                    if self.i >= self.b.len() {
                        return Err("JSON array unterminated".into());
                    }
                    if self.b[self.i] == b',' {
                        self.i += 1;
                        continue;
                    }
                    if self.b[self.i] == b']' {
                        self.i += 1;
                        break;
                    }
                    return Err("JSON expected ',' or ']'".into());
                }
                Ok(J::Arr(a))
            }
            b'"' => {
                self.i += 1;
                let mut s = String::new();
                while self.i < self.b.len() {
                    let c = self.b[self.i];
                    self.i += 1;
                    if c == b'"' {
                        return Ok(J::Str(s));
                    }
                    if c == b'\\' {
                        if self.i >= self.b.len() {
                            return Err("JSON bad escape".into());
                        }
                        let e = self.b[self.i];
                        self.i += 1;
                        match e {
                            b'"' => s.push('"'),
                            b'\\' => s.push('\\'),
                            b'/' => s.push('/'),
                            b'n' => s.push('\n'),
                            b'r' => s.push('\r'),
                            b't' => s.push('\t'),
                            b'b' => s.push('\u{0008}'),
                            b'f' => s.push('\u{000c}'),
                            b'u' => {
                                if self.i + 4 > self.b.len() {
                                    return Err("JSON bad \\u".into());
                                }
                                let h = std::str::from_utf8(&self.b[self.i..self.i + 4])
                                    .map_err(|_| "JSON bad utf8")?;
                                let cp = u32::from_str_radix(h, 16).map_err(|_| "JSON bad \\u hex")?;
                                self.i += 4;
                                s.push(char::from_u32(cp).unwrap_or('?'));
                            }
                            _ => return Err("JSON unknown escape".into()),
                        }
                    } else {
                        s.push(c as char);
                    }
                }
                Err("JSON string unterminated".into())
            }
            b't' => {
                if self.b[self.i..].starts_with(b"true") {
                    self.i += 4;
                    Ok(J::Bool(true))
                } else {
                    Err("JSON bad literal".into())
                }
            }
            b'f' => {
                if self.b[self.i..].starts_with(b"false") {
                    self.i += 5;
                    Ok(J::Bool(false))
                } else {
                    Err("JSON bad literal".into())
                }
            }
            b'n' => {
                if self.b[self.i..].starts_with(b"null") {
                    self.i += 4;
                    Ok(J::Null)
                } else {
                    Err("JSON bad literal".into())
                }
            }
            _ => {
                let st = self.i;
                while self.i < self.b.len() {
                    let c = self.b[self.i];
                    if c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E') {
                        self.i += 1;
                    } else {
                        break;
                    }
                }
                let s = std::str::from_utf8(&self.b[st..self.i]).map_err(|_| "JSON bad number")?;
                let x: f64 = s.parse().map_err(|_| format!("JSON bad number {s}"))?;
                Ok(J::Num(x))
            }
        }
    }
}

fn parse_json(s: &str) -> Result<J, String> {
    let mut p = JParser { b: s.as_bytes(), i: 0 };
    p.parse()
}

// -------------------------- HaPPY exact GF(2) model --------------------------
// Ported from hologram-rev/tools/happy_qec.rs (star patch: 6 perfect tensors,
// 20 boundary qubits, 6 bulk qubits, 26 stabilizer generators).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pauli {
    x: u64,
    z: u64,
    p: u8,
}

impl Pauli {
    fn identity() -> Pauli {
        Pauli { x: 0, z: 0, p: 0 }
    }
}

fn pmul(a: &Pauli, b: &Pauli) -> Pauli {
    let phase = (a.p as u32 + b.p as u32 + 2 * ((a.z & b.x).count_ones() & 1)) & 3;
    Pauli { x: a.x ^ b.x, z: a.z ^ b.z, p: phase as u8 }
}

fn commutes(a: &Pauli, b: &Pauli) -> bool {
    (((a.x & b.z) ^ (a.z & b.x)).count_ones() & 1) == 0
}

fn pauli_from_str(s: &str, offset: usize) -> Pauli {
    let mut x = 0u64;
    let mut z = 0u64;
    let mut p = 0u32;
    for (i, ch) in s.chars().enumerate() {
        let q = offset + i;
        match ch {
            'I' => {}
            'X' => x |= 1u64 << q,
            'Z' => z |= 1u64 << q,
            'Y' => {
                x |= 1u64 << q;
                z |= 1u64 << q;
                p += 1;
            }
            _ => panic!("bad Pauli"),
        }
    }
    Pauli { x, z, p: (p & 3) as u8 }
}

fn sym128(g: &Pauli, n: usize) -> u128 {
    (g.x as u128) | ((g.z as u128) << n)
}

fn sym64(g: &Pauli, n: usize) -> u64 {
    g.x | (g.z << n)
}

fn rank_u128(rows: &[u128]) -> usize {
    let mut basis = [0u128; 128];
    let mut rank = 0usize;
    for &row in rows {
        let mut v = row;
        while v != 0 {
            let p = 127 - v.leading_zeros() as usize;
            if basis[p] != 0 {
                v ^= basis[p];
            } else {
                basis[p] = v;
                rank += 1;
                break;
            }
        }
    }
    rank
}

fn rank_masks(rows: &[u64]) -> usize {
    let mut basis = [0u64; 64];
    let mut rank = 0usize;
    for &row in rows {
        let mut v = row;
        while v != 0 {
            let p = 63 - v.leading_zeros() as usize;
            if basis[p] != 0 {
                v ^= basis[p];
            } else {
                basis[p] = v;
                rank += 1;
                break;
            }
        }
    }
    rank
}

fn validate_state(gens: &[Pauli], n: usize, what: &str) -> Result<(), String> {
    if gens.len() != n {
        return Err(format!("{what}: expected {n} generators, got {}", gens.len()));
    }
    for i in 0..n {
        for j in 0..i {
            if !commutes(&gens[i], &gens[j]) {
                return Err(format!("{what}: generators {i},{j} anticommute"));
            }
        }
    }
    let rows: Vec<u128> = gens.iter().map(|g| sym128(g, n)).collect();
    let r = rank_u128(&rows);
    if r != n {
        return Err(format!("{what}: stabilizer rank {r} != {n}"));
    }
    Ok(())
}

fn product_for_target(gens: &[Pauli], n: usize, target: &Pauli) -> Result<Pauli, String> {
    let m = gens.len();
    let mut bv = [0u128; 128];
    let mut bc = [0u128; 128];
    for (i, g) in gens.iter().enumerate() {
        let mut v = sym128(g, n);
        let mut c = 1u128 << i;
        while v != 0 {
            let p = 127 - v.leading_zeros() as usize;
            if bv[p] != 0 {
                v ^= bv[p];
                c ^= bc[p];
            } else {
                bv[p] = v;
                bc[p] = c;
                break;
            }
        }
    }
    let mut v = sym128(target, n);
    let mut c = 0u128;
    while v != 0 {
        let p = 127 - v.leading_zeros() as usize;
        if bv[p] == 0 {
            return Err("Pauli not in stabilizer span".into());
        }
        v ^= bv[p];
        c ^= bc[p];
    }
    let mut prod = Pauli::identity();
    for i in 0..m {
        if (c >> i) & 1 != 0 {
            prod = pmul(&prod, &gens[i]);
        }
    }
    if prod.x != target.x || prod.z != target.z {
        return Err("stabilizer span product mismatch".into());
    }
    Ok(prod)
}

fn measure_postselect_plus(gens: &mut Vec<Pauli>, n: usize, p_in: Pauli) -> Result<(), String> {
    let k = gens.iter().position(|g| !commutes(g, &p_in));
    match k {
        Some(k) => {
            let gk = gens[k];
            let mut ng = Vec::with_capacity(gens.len());
            for (i, g) in gens.iter().enumerate() {
                if i == k {
                    continue;
                }
                if !commutes(g, &p_in) {
                    ng.push(pmul(g, &gk));
                } else {
                    ng.push(*g);
                }
            }
            ng.push(p_in);
            *gens = ng;
            Ok(())
        }
        None => {
            let prod = product_for_target(gens, n, &p_in)?;
            if prod.p == p_in.p {
                Ok(())
            } else if (prod.p + 2) & 3 == p_in.p {
                Err("deterministic -1 measurement; +1 impossible".into())
            } else {
                Err("inconsistent stabilizer phase".into())
            }
        }
    }
}

fn compress_mask(m: u64, lo: usize, hi: usize) -> u64 {
    let low_mask = if lo == 0 { 0 } else { (1u64 << lo) - 1 };
    let low = m & low_mask;
    let width = hi - lo - 1;
    let mid_mask = if width == 0 { 0 } else { (1u64 << width) - 1 };
    let mid = ((m >> (lo + 1)) & mid_mask) << lo;
    let high = (m >> (hi + 1)) << (hi - 1);
    low | mid | high
}

fn code5_generators(offset: usize) -> Vec<Pauli> {
    let pats = ["XZZXI", "IXZZX", "XIXZZ", "ZXIXZ"];
    pats.iter().map(|s| pauli_from_str(s, offset)).collect()
}

fn tensor6_generators(offset: usize) -> Vec<Pauli> {
    let mut out = code5_generators(offset);
    let mut x = 0u64;
    let mut z = 0u64;
    for i in 0..6 {
        x |= 1u64 << (offset + i);
        z |= 1u64 << (offset + i);
    }
    out.push(Pauli { x, z: 0, p: 0 });
    out.push(Pauli { x: 0, z, p: 0 });
    out
}

struct HappyNetwork {
    gens: Vec<Pauli>,
    n: usize,
    bulk_pos: Vec<usize>,
    boundary_pos: Vec<usize>,
    bulk_cols: Vec<u64>,
    h_tables: [[u64; 256]; 8],
    h_rank: usize,
    encoder_rank: usize,
}

fn build_happy_network() -> Result<HappyNetwork, String> {
    let n_tensors = 6usize;
    let n0 = 6 * n_tensors;
    let mut gens: Vec<Pauli> = Vec::new();
    for t in 0..n_tensors {
        gens.extend(tensor6_generators(6 * t));
    }
    validate_state(&gens, n0, "network initial product")?;
    let mut orig: Vec<usize> = (0..n0).collect();
    let mut n = n0;
    let edges_orig = [(0usize, 6usize), (1, 12), (2, 18), (3, 24), (4, 30)];
    for (u0, v0) in edges_orig {
        let u = orig.iter().position(|&x| x == u0).ok_or("missing u")?;
        let v = orig.iter().position(|&x| x == v0).ok_or("missing v")?;
        let xx = Pauli { x: (1u64 << u) | (1u64 << v), z: 0, p: 0 };
        let zz = Pauli { x: 0, z: (1u64 << u) | (1u64 << v), p: 0 };
        measure_postselect_plus(&mut gens, n, xx)?;
        measure_postselect_plus(&mut gens, n, zz)?;
        let pair_mask = (1u64 << u) | (1u64 << v);
        let mut keep = Vec::new();
        let mut pair_count = 0usize;
        for g in gens.drain(..) {
            if ((g.x | g.z) & !pair_mask) == 0 {
                pair_count += 1;
                continue;
            }
            let mut gg = g;
            if (gg.x & pair_mask) != 0 {
                gg = pmul(&gg, &xx);
            }
            if (gg.z & pair_mask) != 0 {
                gg = pmul(&gg, &zz);
            }
            if ((gg.x | gg.z) & pair_mask) != 0 {
                return Err("could not eliminate contracted pair".into());
            }
            keep.push(gg);
        }
        if pair_count != 2 {
            return Err("contracted pair stabilizer count != 2".into());
        }
        gens = keep;
        let (lo, hi) = if u < v { (u, v) } else { (v, u) };
        for g in gens.iter_mut() {
            g.x = compress_mask(g.x, lo, hi);
            g.z = compress_mask(g.z, lo, hi);
        }
        orig.retain(|&x| x != u0 && x != v0);
        n -= 2;
    }
    if n != 26 {
        return Err(format!("HaPPY network n={n} != 26"));
    }
    validate_state(&gens, n, "contracted HaPPY network")?;
    let orig_remaining = orig.clone();
    let bulk_orig = [5usize, 11, 17, 23, 29, 35];
    let bulk_pos: Vec<usize> = bulk_orig
        .iter()
        .map(|q| orig_remaining.iter().position(|x| x == q).ok_or("missing bulk"))
        .collect::<Result<_, _>>()?;
    let mut boundary_pos = Vec::new();
    for t in 1..=5usize {
        for leg in 1..=4usize {
            let q = 6 * t + leg;
            boundary_pos.push(
                orig_remaining
                    .iter()
                    .position(|x| x == &q)
                    .ok_or("missing boundary")?,
            );
        }
    }
    if boundary_pos.len() != 20 || bulk_pos.len() != 6 {
        return Err("HaPPY boundary/bulk count mismatch".into());
    }

    // Exact bulk-projection solver: split each generator into boundary q and
    // bulk o symplectic vectors, build a bulk basis carrying q, and solve
    // q0_for_bulk(1<<j) for each of the 6 bulk X logicals.
    let b = 20usize;
    let l = 6usize;
    let mut sec_v = [0u64; 64];
    let mut sec_q = [0u64; 64];
    for g in gens.iter() {
        let mut xb = 0u64;
        let mut zb = 0u64;
        let mut xl = 0u64;
        let mut zl = 0u64;
        for (i, &pos) in boundary_pos.iter().enumerate() {
            if (g.x >> pos) & 1 != 0 {
                xb |= 1u64 << i;
            }
            if (g.z >> pos) & 1 != 0 {
                zb |= 1u64 << i;
            }
        }
        for (i, &pos) in bulk_pos.iter().enumerate() {
            if (g.x >> pos) & 1 != 0 {
                xl |= 1u64 << i;
            }
            if (g.z >> pos) & 1 != 0 {
                zl |= 1u64 << i;
            }
        }
        let q = xb | (zb << b);
        let mut v = xl | (zl << l);
        let mut qq = q;
        while v != 0 {
            let p = 63 - v.leading_zeros() as usize;
            if sec_v[p] != 0 {
                v ^= sec_v[p];
                qq ^= sec_q[p];
            } else {
                sec_v[p] = v;
                sec_q[p] = qq;
                break;
            }
        }
    }
    let q0_for_bulk = |o: u64| -> Result<u64, String> {
        let mut v = o;
        let mut q = 0u64;
        while v != 0 {
            let p = 63 - v.leading_zeros() as usize;
            if sec_v[p] == 0 {
                return Err("bulk vector not in projection".into());
            }
            v ^= sec_v[p];
            q ^= sec_q[p];
        }
        Ok(q)
    };
    let mut bulk_cols = Vec::new();
    for j in 0..l {
        let q = q0_for_bulk(1u64 << j)?;
        // X part of the boundary recovery representative for bulk X_j.
        bulk_cols.push(q & ((1u64 << b) - 1));
    }
    let encoder_rank = rank_masks(&bulk_cols);
    if encoder_rank == 0 {
        return Err("HaPPY bulk encoder rank zero".into());
    }
    // Linear GF(2) encoding layer on the 64-bit register:
    // bits 0..19 boundary, 20..25 bulk, 26..51 X-stabilizer syndrome, 52..63 aux.
    let mut h_cols = [0u64; 64];
    for j in 0..64 {
        let mut out = 1u64 << j;
        if (20..26).contains(&j) {
            out ^= bulk_cols[j - 20] & ((1u64 << 20) - 1);
        }
        if j < 26 {
            for r in 0..26 {
                if ((gens[r].x >> j) & 1) != 0 {
                    out ^= 1u64 << (26 + r);
                }
            }
            out ^= 1u64 << (52 + (j % 12));
        }
        h_cols[j] = out;
    }
    let h_rank = rank_masks(&h_cols);
    if h_rank != 64 {
        return Err(format!("HaPPY GF(2) encoding matrix rank {h_rank} != 64"));
    }
    let mut h_tables = [[0u64; 256]; 8];
    for p in 0..8 {
        for m in 0..256usize {
            let mut acc = 0u64;
            for bit in 0..8 {
                if (m >> bit) & 1 != 0 {
                    acc ^= h_cols[p * 8 + bit];
                }
            }
            h_tables[p][m] = acc;
        }
    }
    Ok(HappyNetwork {
        gens,
        n,
        bulk_pos,
        boundary_pos,
        bulk_cols,
        h_tables,
        h_rank,
        encoder_rank,
    })
}

impl HappyNetwork {
    fn apply_h(&self, v: u64) -> u64 {
        let mut out = 0u64;
        for p in 0..8 {
            out ^= self.h_tables[p][((v >> (8 * p)) & 0xff) as usize];
        }
        out
    }
    fn layer(&self, mut v: u64, theta: u64, l: usize) -> u64 {
        v = self.apply_h(v);
        let (ra, rb) = rot_schedule(l);
        let key_a = theta.rotate_left(ra);
        v ^= v.rotate_left(ra) & key_a;
        v ^= theta.rotate_left(rb);
        v
    }
    fn eval(&self, mut v: u64, theta: u64, steps: usize) -> u64 {
        for l in 0..steps {
            v = self.layer(v, theta, l);
        }
        v
    }
    fn eval_toggle(
        &self,
        mut v: u64,
        theta: u64,
        steps: usize,
        pert_layer: usize,
        pert_bit: u32,
    ) -> u64 {
        let delta = 1u64 << pert_bit;
        for l in 0..steps {
            v = self.apply_h(v);
            let th = if l == pert_layer { theta ^ delta } else { theta };
            let (ra, rb) = rot_schedule(l);
            let key_a = th.rotate_left(ra);
            v ^= v.rotate_left(ra) & key_a;
            v ^= th.rotate_left(rb);
        }
        v
    }
    fn affine_check(&self, theta: u64, steps: usize) -> bool {
        let x = 0x0123456789abcdefu64;
        let y = 0xfedcba9876543210u64;
        let f = |v: u64| self.eval(v, theta, steps);
        f(x ^ y) == (f(x) ^ f(y) ^ f(0))
    }
}

// -------------------------- Arm A netlist simulation --------------------------

#[derive(Clone, Copy, Debug)]
enum Gate {
    Not(usize),
    Cnot(usize, usize),
    Toffoli(usize, usize, usize),
}

struct Netlist {
    wires: usize,
    gates: Vec<Gate>,
    st_wire: usize,
    theta_wire: usize,
    layer_key_wires: Vec<usize>,
    out_wire: usize,
    coyote_gate_count: i64,
    netlist_sha_reported: String,
    garbage_bits_max: i64,
    landauer: f64,
}

fn parse_netlist(text: &str) -> Result<Netlist, String> {
    let j = parse_json(text)?;
    if j.get("verdict").and_then(|x| x.as_str()) != Some("pass") {
        return Err("rev_emit verdict not pass".into());
    }
    let f = j
        .get("functions")
        .and_then(|x| x.as_arr())
        .and_then(|a| a.first())
        .ok_or("rev_emit missing function")?;
    if f.get("name").and_then(|x| x.as_str()) != Some("fisher_stack") {
        return Err("rev_emit function name != fisher_stack".into());
    }
    if !f.get("supported").and_then(|x| x.as_bool()).unwrap_or(false)
        || !f.get("verified").and_then(|x| x.as_bool()).unwrap_or(false)
    {
        return Err("rev_emit function not supported/verified".into());
    }
    let er = f.get("erasure").ok_or("rev_emit missing erasure")?;
    let garbage_bits_max = er.get("garbage_bits_max").and_then(|x| x.as_i64()).ok_or("missing garbage")?;
    let landauer = er
        .get("landauer_floor_joules")
        .and_then(|x| x.as_f64())
        .ok_or("missing landauer")?;
    if garbage_bits_max != 0 || landauer != 0.0 {
        return Err(format!("rev_emit erasure failure garbage={garbage_bits_max} landauer={landauer}"));
    }
    let wires = f.get("wires").and_then(|x| x.as_i64()).ok_or("missing wires")? as usize;
    let mut st_wire = None;
    let mut theta_wire = None;
    let mut named_theta: Vec<(usize, usize)> = Vec::new();
    for inp in f.get("inputs").and_then(|x| x.as_arr()).ok_or("missing inputs")? {
        let name = inp.get("name").and_then(|x| x.as_str()).ok_or("input name")?;
        let w = inp.get("wire").and_then(|x| x.as_i64()).ok_or("input wire")? as usize;
        if name == "st" {
            st_wire = Some(w);
        } else if name == "theta" {
            theta_wire = Some(w);
        } else if let Some(rest) = name.strip_prefix("theta_") {
            let idx: usize = rest
                .parse()
                .map_err(|_| format!("bad per-layer theta input name {name}"))?;
            named_theta.push((idx, w));
        }
    }
    named_theta.sort_by_key(|x| x.0);
    for (pos, (idx, _)) in named_theta.iter().enumerate() {
        if *idx != pos {
            return Err(format!("non-contiguous per-layer theta index {idx} at {pos}"));
        }
    }
    let layer_key_wires: Vec<usize> = named_theta.iter().map(|x| x.1).collect();
    let out_wire = f
        .get("outputs")
        .and_then(|x| x.as_arr())
        .and_then(|a| a.first())
        .and_then(|o| o.get("wire"))
        .and_then(|x| x.as_i64())
        .ok_or("missing output wire")? as usize;
    let st_wire = st_wire.ok_or("missing st input")?;
    let theta_wire = match theta_wire {
        Some(w) => w,
        None if !layer_key_wires.is_empty() => layer_key_wires[0],
        None => return Err("missing theta input".into()),
    };
    let gates_json = f.get("gates_ir").and_then(|x| x.as_arr()).ok_or("missing gates_ir")?;
    let mut gates = Vec::with_capacity(gates_json.len());
    for g in gates_json {
        let a = g.as_arr().ok_or("gate not array")?;
        let k = a.first().and_then(|x| x.as_str()).ok_or("gate kind")?;
        let w = |idx: usize| -> Result<usize, String> {
            Ok(a.get(idx).and_then(|x| x.as_i64()).ok_or("gate wire")? as usize)
        };
        let gate = match k {
            "n" => Gate::Not(w(1)?),
            "c" => Gate::Cnot(w(1)?, w(2)?),
            "t" => Gate::Toffoli(w(1)?, w(2)?, w(3)?),
            _ => return Err(format!("unknown gate kind {k}")),
        };
        for wire in match gate {
            Gate::Not(t) => vec![t],
            Gate::Cnot(c, t) => vec![c, t],
            Gate::Toffoli(a, b, t) => vec![a, b, t],
        } {
            if wire >= wires {
                return Err("gate wire out of range".into());
            }
        }
        gates.push(gate);
    }
    let coyote_gate_count = f.get("gates").and_then(|x| x.as_i64()).ok_or("missing gates")?;
    if coyote_gate_count as usize != gates.len() {
        return Err("gates count mismatch".into());
    }
    let netlist_sha_reported = f
        .get("netlist_sha256")
        .and_then(|x| x.as_str())
        .ok_or("missing netlist_sha256")?
        .to_string();
    Ok(Netlist {
        wires,
        gates,
        st_wire,
        theta_wire,
        layer_key_wires,
        out_wire,
        coyote_gate_count,
        netlist_sha_reported,
        garbage_bits_max,
        landauer,
    })
}

const ALL65: u128 = (1u128 << 65) - 1;
const ALL64: u128 = (1u128 << 64) - 1;

struct FisherRaw {
    d2_sums: Vec<u64>,
    collision_count: u64,
    distinct_outputs: u64,
}

// Real implementation: accumulates popcount(delta)^2 exactly.
fn fisher_a_netlist_main(net: &Netlist, probes: &[u64], theta: u64, depth: usize) -> Result<FisherRaw, String> {
    let mut d2_sums = vec![0u64; P];
    let mut outputs = HashSet::new();
    let mut wires = vec![0u128; net.wires];
    for &x in probes {
        for w in wires.iter_mut() {
            *w = 0;
        }
        for b in 0..W {
            if (x >> b) & 1 != 0 {
                wires[net.st_wire + b] = ALL65;
            }
        }
        for b in 0..W {
            let base = (theta >> b) & 1 != 0;
            let mut m = if base { ALL65 } else { 0 };
            let flip_mask = 1u128 << (b + 1);
            if base {
                m &= !flip_mask;
            } else {
                m |= flip_mask;
            }
            wires[net.theta_wire + b] = m;
        }
        for g in &net.gates {
            match *g {
                Gate::Not(t) => wires[t] = !wires[t] & ALL65,
                Gate::Cnot(c, t) => wires[t] ^= wires[c],
                Gate::Toffoli(a, b, t) => wires[t] ^= wires[a] & wires[b],
            }
        }
        let mut y0 = 0u64;
        let mut d = [0u32; P];
        for b in 0..W {
            let val = wires[net.out_wire + b] & ALL65;
            let base = val & 1 != 0;
            if base {
                y0 |= 1u64 << b;
            }
            let mut diff = ((val >> 1) & ALL64) ^ if base { ALL64 } else { 0 };
            while diff != 0 {
                let i = diff.trailing_zeros() as usize;
                d[i] += 1;
                diff &= diff - 1;
            }
        }
        let expected = eval_a(x, theta, depth);
        if y0 != expected {
            return Err(format!(
                "Arm A netlist/source mismatch depth {depth}: {:016x} vs {:016x}",
                y0, expected
            ));
        }
        outputs.insert(y0);
        for i in 0..P {
            d2_sums[i] += (d[i] as u64) * (d[i] as u64);
        }
    }
    let distinct = outputs.len() as u64;
    Ok(FisherRaw {
        d2_sums,
        collision_count: M as u64 - distinct,
        distinct_outputs: distinct,
    })
}

fn fisher_b(probes: &[u64], theta: u64, steps: usize) -> FisherRaw {
    let mut d2_sums = vec![0u64; P];
    let mut outputs = HashSet::new();
    for &x in probes {
        let y0 = eval_b(x, theta, steps);
        outputs.insert(y0);
        for i in 0..P {
            let y1 = eval_b(x, theta ^ (1u64 << i), steps);
            let d = (y0 ^ y1).count_ones() as u64;
            d2_sums[i] += d * d;
        }
    }
    let distinct = outputs.len() as u64;
    FisherRaw {
        d2_sums,
        collision_count: M as u64 - distinct,
        distinct_outputs: distinct,
    }
}

fn fisher_c(net: &HappyNetwork, probes: &[u64], theta: u64, steps: usize) -> FisherRaw {
    let mut d2_sums = vec![0u64; P];
    let mut outputs = HashSet::new();
    for &x in probes {
        let y0 = net.eval(x, theta, steps);
        outputs.insert(y0);
        for i in 0..P {
            let y1 = net.eval(x, theta ^ (1u64 << i), steps);
            let d = (y0 ^ y1).count_ones() as u64;
            d2_sums[i] += d * d;
        }
    }
    let distinct = outputs.len() as u64;
    FisherRaw {
        d2_sums,
        collision_count: M as u64 - distinct,
        distinct_outputs: distinct,
    }
}

// -------------------------- interval summary --------------------------

#[derive(Clone)]
struct SummaryMetrics {
    ratio: Iv,
    log_ratio: Iv,
    gini: Iv,
    top1_mass: Iv,
    eff_rank: Iv,
    mean_tier1: Iv,
    mean_tier3: Iv,
    threshold_status: &'static str,
}

struct Factor {
    c_over_m: Iv, // (1 + (ln 3)^2) / M
}

fn make_factor() -> Factor {
    let ln3 = ln_point(&Dyadic::from_i128(3));
    let c = Iv::one().add(&ln3.square());
    let c_over_m = c.div_small(M as u32);
    Factor { c_over_m }
}

fn classify_threshold(iv: &Iv) -> &'static str {
    let one_hundred = Iv::from_i128(THRESHOLD).lo;
    if iv.lo.cmp_val(&one_hundred) == Ordering::Greater {
        "clears_gt_100"
    } else if iv.hi.cmp_val(&one_hundred) != Ordering::Greater {
        "not_clear_le_100"
    } else {
        "straddles_100"
    }
}

#[derive(Clone)]
struct DiagEntry {
    parameter: usize,
    delta_sq_sum: u64,
    value: Iv,
}

fn summarize_raw(raw: &FisherRaw, factor: &Factor) -> Result<(Vec<DiagEntry>, SummaryMetrics), String> {
    let mut entries: Vec<DiagEntry> = raw
        .d2_sums
        .iter()
        .enumerate()
        .map(|(i, &d2)| {
            let value = Iv::from_i128(d2 as i128).mul(&factor.c_over_m);
            DiagEntry { parameter: i, delta_sq_sum: d2, value }
        })
        .collect();
    // Exact ordering by integer delta_sq_sum because C/M is a common positive factor.
    entries.sort_by(|a, b| {
        a.delta_sq_sum
            .cmp(&b.delta_sq_sum)
            .then(a.parameter.cmp(&b.parameter))
    });
    if entries[0].delta_sq_sum == 0 {
        return Err("Tier 3 contains an exact zero Fisher entry; fail-closed".into());
    }
    // P=64 -> Tier3 bottom 50% = 32, Tier2 middle 49% = 31, Tier1 top 1% = 1.
    let n3 = 32usize;
    let n2 = 31usize;
    let n1 = 1usize;
    assert_eq!(n1 + n2 + n3, P);
    let tier3 = &entries[0..n3];
    let _tier2 = &entries[n3..n3 + n2];
    let tier1 = &entries[n3 + n2..P];

    let sum_iv = |slice: &[DiagEntry]| -> Iv {
        let mut s = Iv::zero();
        for e in slice {
            s = s.add(&e.value);
        }
        s
    };
    let sum3 = sum_iv(tier3);
    let sum1 = sum_iv(tier1);
    let sum_all = sum_iv(&entries);
    let sum2_sq = {
        let mut s = Iv::zero();
        for e in &entries {
            s = s.add(&e.value.square());
        }
        s
    };
    let mean3 = sum3.div_small(n3 as u32);
    let mean1 = sum1.div_small(n1 as u32);
    let ratio = mean1.div_pos(&mean3);
    let log_ratio = ln_interval(&ratio);
    // Gini for ascending nonnegative values:
    // (2 * sum_i i*x_i)/(n*sum x) - (n+1)/n
    let mut weighted = Iv::zero();
    for (idx, e) in entries.iter().enumerate() {
        let rank = Iv::from_i128((idx + 1) as i128);
        weighted = weighted.add(&rank.mul(&e.value));
    }
    let gini = weighted
        .mul_small(2)
        .div_pos(&sum_all.mul_small(P as u32))
        .sub(&Iv::from_i128(P as i128 + 1).div_small(P as u32));
    let top1_mass = sum1.div_pos(&sum_all);
    let total_sq = sum_all.square();
    let eff_rank = total_sq.div_pos(&sum2_sq);
    let threshold_status = classify_threshold(&ratio);

    let metrics = SummaryMetrics {
        ratio,
        log_ratio,
        gini,
        top1_mass,
        eff_rank,
        mean_tier1: mean1,
        mean_tier3: mean3,
        threshold_status,
    };
    Ok((entries, metrics))
}

fn entries_json(entries: &[DiagEntry]) -> String {
    let mut s = String::from("[");
    for (i, e) in entries.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!(
            "{{\"rank\":{},\"parameter\":{},\"delta_sq_sum\":{},\"value\":{}}}",
            i + 1,
            e.parameter,
            e.delta_sq_sum,
            e.value.to_json_fields()
        ));
    }
    s.push(']');
    s
}

fn metrics_json(m: &SummaryMetrics) -> String {
    format!(
        "{{\"t1_t3\":{},\"t1_t3_threshold_status\":\"{}\",\"log_t1_t3\":{},\"gini\":{},\"top1_mass\":{},\"effective_rank\":{},\"mean_tier1\":{},\"mean_tier3\":{},\"clears_gt_100\":{},\"not_clear_le_100\":{},\"straddles_100\":{}}}",
        m.ratio.to_json_fields(),
        m.threshold_status,
        m.log_ratio.to_json_fields(),
        m.gini.to_json_fields(),
        m.top1_mass.to_json_fields(),
        m.eff_rank.to_json_fields(),
        m.mean_tier1.to_json_fields(),
        m.mean_tier3.to_json_fields(),
        m.threshold_status == "clears_gt_100",
        m.threshold_status == "not_clear_le_100",
        m.threshold_status == "straddles_100",
    )
}

// -------------------------- coyote gate pipeline --------------------------

struct GateReceipt {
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
    prove_pass: bool,
    prove_equiv_forward: bool,
    prove_reversing: bool,
    proof_path: String,
    proof_sha256: String,
    c11_pass: bool,
    c11_log: String,
    revcheck_log: String,
    therm_log: String,
    prove_log: String,
}

fn run_cmd(bin: &str, args: &[String]) -> Result<(bool, String, String), String> {
    let out = Command::new(bin)
        .args(args)
        .output()
        .map_err(|e| format!("spawn {bin}: {e}"))?;
    let so = String::from_utf8_lossy(&out.stdout).to_string();
    let se = String::from_utf8_lossy(&out.stderr).to_string();
    Ok((out.status.success(), so, se))
}

fn write_log(path: &Path, text: &str) -> Result<(), String> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).map_err(|e| format!("mkdir {}: {e}", p.display()))?;
    }
    fs::write(path, text).map_err(|e| format!("write {}: {e}", path.display()))
}

fn gen_arm_a_source(depth: usize) -> String {
    let mut s = String::new();
    s.push_str("// Generated deterministic Arm A reversible stack (W=64, P=64).\n");
    s.push_str("// Each layer couples the 64-bit state to rotated theta keys with\n");
    s.push_str("// NOT/CNOT/Toffoli-lowered XOR and modular add operations.\n");
    s.push_str("rev host fn fisher_stack(st: i64, theta: i64) -> i64 {\n");
    s.push_str("    var v = st;\n");
    for l in 0..depth {
        let (ra, rb) = rot_schedule(l);
        s.push_str(&format!("    v ^= rotl(theta, {});\n", ra));
        s.push_str(&format!("    v += rotl(theta, {});\n", rb));
    }
    s.push_str("    return v;\n}\n\n");
    s.push_str("host fn main() -> i64 {\n    return 0;\n}\n");
    s
}

fn gen_arm_a_per_layer_source(depth: usize) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "// Generated deterministic per-layer-keyed Arm A reversible stack (W=64, keys={depth}*64).\n"
    ));
    s.push_str("// Each layer uses its own 64-bit theta_l key argument (64*L key bits total) with\n");
    s.push_str("// NOT/CNOT/Toffoli-lowered XOR and modular add operations.\n");
    s.push_str("rev host fn fisher_stack(st: i64");
    for l in 0..depth {
        s.push_str(&format!(", theta_{l}: i64"));
    }
    s.push_str(") -> i64 {\n");
    s.push_str("    var v = st;\n");
    for l in 0..depth {
        let (ra, rb) = rot_schedule(l);
        s.push_str(&format!("    v ^= rotl(theta_{l}, {ra});\n"));
        s.push_str(&format!("    v += rotl(theta_{l}, {rb});\n"));
    }
    s.push_str("    return v;\n}\n\n");
    s.push_str("host fn main() -> i64 {\n    return 0;\n}\n");
    s
}

fn gen_arm_b_source(depth: usize) -> String {
    let mut s = String::new();
    s.push_str("// Generated deterministic Arm B irreversible control (W=64, P=64).\n");
    s.push_str("// Matched shared parameter table: AND key_a, XOR key_b per layer.\n");
    s.push_str("host fn fisher_stack(st: i64, theta: i64) -> i64 {\n");
    s.push_str("    var v = st;\n");
    for l in 0..depth {
        let (ra, rb) = rot_schedule(l);
        s.push_str(&format!("    v = bitand(v, rotl(theta, {}));\n", ra));
        s.push_str(&format!("    v = bitxor(v, rotl(theta, {}));\n", rb));
    }
    s.push_str("    return v;\n}\n\n");
    s.push_str("host fn main() -> i64 {\n    return 0;\n}\n");
    s
}

fn gate_pipeline<F>(
    out_dir: &Path,
    depth: usize,
    coyote: &str,
    c11: &str,
    progress: &F,
) -> Result<(GateReceipt, Netlist), String>
where
    F: Fn(&str),
{
    let src_dir = out_dir.join("sources");
    let net_dir = out_dir.join("netlists");
    let log_dir = out_dir.join("logs");
    fs::create_dir_all(&src_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&net_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&log_dir).map_err(|e| e.to_string())?;
    let src_path = src_dir.join(format!("armA_L{depth}.cy"));
    let src = gen_arm_a_source(depth);
    fs::write(&src_path, &src).map_err(|e| format!("write source: {e}"))?;
    let src_sha = sha_file(&src_path)?;
    let src_str = src_path.to_string_lossy().to_string();

    // check
    let (ok, so, se) = run_cmd(coyote, &["check".into(), src_str.clone()])?;
    let check_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.check.log")), &check_log)?;
    if !ok {
        return Err(format!("Arm A L={depth} coyote check failed: {check_log}"));
    }

    // revcheck --tol 0
    let (ok, so, se) = run_cmd(
        coyote,
        &["revcheck".into(), src_str.clone(), "--tol".into(), "0".into()],
    )?;
    let revcheck_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.revcheck.log")), &revcheck_log)?;
    let revcheck_pass = ok && so.contains("✓ pass — inv∘f = id on every rev pair");
    let max_diff_zero = so.contains("max|Δ| 0.000000");
    if !revcheck_pass || !max_diff_zero {
        return Err(format!("Arm A L={depth} revcheck --tol 0 failed: {revcheck_log}"));
    }

    // rev_emit --json
    let (ok, so, se) = run_cmd(
        coyote,
        &["rev_emit".into(), src_str.clone(), "--json".into()],
    )?;
    let emit_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.rev_emit.log")), &emit_log)?;
    if !ok {
        return Err(format!("Arm A L={depth} rev_emit failed: {emit_log}"));
    }
    let net_path = net_dir.join(format!("armA_L{depth}.net.json"));
    fs::write(&net_path, &so).map_err(|e| format!("write netlist: {e}"))?;
    let netlist_sha = sha_file(&net_path)?;
    let net = parse_netlist(&so).map_err(|e| format!("Arm A L={depth} netlist parse: {e}"))?;
    let net_json = parse_json(&so)?;
    let f0 = net_json
        .get("functions")
        .and_then(|x| x.as_arr())
        .and_then(|a| a.first())
        .ok_or("missing function in net json")?;
    let gc = f0.get("gate_counts").ok_or("missing gate_counts")?;
    let cnot = gc.get("cnot").and_then(|x| x.as_i64()).unwrap_or(-1);
    let toffoli = gc.get("toffoli").and_then(|x| x.as_i64()).unwrap_or(-1);
    let not = gc.get("not").and_then(|x| x.as_i64()).unwrap_or(-1);
    let bits = net_json.get("bits").and_then(|x| x.as_i64()).unwrap_or(-1);
    let garbage_bits_max = net.garbage_bits_max;
    let landauer_floor_joules = net.landauer;
    if bits != 64 || garbage_bits_max != 0 || landauer_floor_joules != 0.0 {
        return Err(format!("Arm A L={depth} width/erasure gate failed"));
    }

    // therm --json
    let (ok, so, se) = run_cmd(coyote, &["therm".into(), src_str.clone(), "--json".into()])?;
    let therm_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.therm.log")), &therm_log)?;
    let tj = parse_json(&so).map_err(|e| format!("therm JSON L={depth}: {e} ({so})"))?;
    let measured = tj
        .get("claim")
        .and_then(|c| c.get("measured"))
        .ok_or("therm missing measured")?;
    let therm_garbage = measured.get("garbage_bits").and_then(|x| x.as_i64()).unwrap_or(-1);
    let therm_landauer = measured
        .get("landauer_floor_joules")
        .and_then(|x| x.as_f64())
        .unwrap_or(-1.0);
    let therm_verdict_pass = ok && tj.get("verdict").and_then(|x| x.as_str()) == Some("pass");
    if !therm_verdict_pass || therm_garbage != 0 || therm_landauer != 0.0 {
        return Err(format!("Arm A L={depth} therm gate failed: {therm_log}"));
    }

    // prove + C11 verification
    let tmp_dir = std::env::temp_dir().join(format!("fisher_proof_{}_{}", std::process::id(), depth));
    fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let proof_path = tmp_dir.join("proof.json");
    let proof_str = proof_path.to_string_lossy().to_string();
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
    let prove_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.prove.log")), &prove_log)?;
    let prove_pass = ok
        && so.contains("machine-checked for all inputs")
        && so.contains("theorem equiv_forward")
        && so.contains("theorem reversing_restores_every_wire");
    let prove_equiv_forward = so.contains("theorem equiv_forward");
    let prove_reversing = so.contains("theorem reversing_restores_every_wire");
    if !prove_pass {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(format!("Arm A L={depth} prove failed: {prove_log}"));
    }
    let proof_sha = sha_file(&proof_path)?;
    let (ok, so, se) = run_cmd(c11, &[proof_str.clone()])?;
    let c11_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.verify_proof.log")), &c11_log)?;
    let c11_pass = ok
        && so.contains("PASS verify_proof")
        && so.contains("gate")
        && so.contains("valid involutions");
    let _ = fs::remove_dir_all(&tmp_dir);
    if !c11_pass {
        return Err(format!("Arm A L={depth} standalone C11 proof check failed: {c11_log}"));
    }
    progress(&format!(
        "Arm A gate PASS L={depth} gates={} cnot={} toffoli={} not={} revcheck tol0 max_diff=0 garbage=0 landauer=0 prove=PASS c11=PASS",
        net.coyote_gate_count, cnot, toffoli, not
    ));

    let receipt = GateReceipt {
        depth,
        source_path: src_path
            .strip_prefix(out_dir)
            .unwrap_or(&src_path)
            .to_string_lossy()
            .to_string(),
        source_sha256: src_sha,
        netlist_path: net_path
            .strip_prefix(out_dir)
            .unwrap_or(&net_path)
            .to_string_lossy()
            .to_string(),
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
        prove_pass,
        prove_equiv_forward,
        prove_reversing,
        proof_path: proof_path.to_string_lossy().to_string(),
        proof_sha256: proof_sha,
        c11_pass,
        revcheck_log,
        therm_log,
        prove_log,
        c11_log,
    };
    Ok((receipt, net))
}

fn gate_pipeline_per_layer<F>(
    out_dir: &Path,
    depth: usize,
    coyote: &str,
    c11: &str,
    progress: &F,
) -> Result<(GateReceipt, Netlist), String>
where
    F: Fn(&str),
{
    let src_dir = out_dir.join("sources");
    let net_dir = out_dir.join("netlists");
    let log_dir = out_dir.join("logs");
    let proof_dir = out_dir.join("proofs");
    fs::create_dir_all(&src_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&net_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&log_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&proof_dir).map_err(|e| e.to_string())?;
    let src_path = src_dir.join(format!("armA_L{depth}.cy"));
    let src = gen_arm_a_per_layer_source(depth);
    fs::write(&src_path, &src).map_err(|e| format!("write per-layer source: {e}"))?;
    let src_sha = sha_file(&src_path)?;
    let src_str = src_path.to_string_lossy().to_string();

    // check
    let (ok, so, se) = run_cmd(coyote, &["check".into(), src_str.clone()])?;
    let check_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.check.log")), &check_log)?;
    if !ok {
        return Err(format!("Arm A per-layer L={depth} coyote check failed: {check_log}"));
    }

    // revcheck --tol 0
    let (ok, so, se) = run_cmd(
        coyote,
        &["revcheck".into(), src_str.clone(), "--tol".into(), "0".into()],
    )?;
    let revcheck_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.revcheck.log")), &revcheck_log)?;
    let revcheck_pass = ok && so.contains("✓ pass — inv∘f = id on every rev pair");
    let max_diff_zero = so.contains("max|Δ| 0.000000");
    if !revcheck_pass || !max_diff_zero {
        return Err(format!(
            "Arm A per-layer L={depth} revcheck --tol 0 failed: {revcheck_log}"
        ));
    }

    // rev_emit --json
    let (ok, so, se) = run_cmd(
        coyote,
        &["rev_emit".into(), src_str.clone(), "--json".into()],
    )?;
    let emit_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.rev_emit.log")), &emit_log)?;
    if !ok {
        return Err(format!("Arm A per-layer L={depth} rev_emit failed: {emit_log}"));
    }
    let net_path = net_dir.join(format!("armA_L{depth}.net.json"));
    fs::write(&net_path, &so).map_err(|e| format!("write per-layer netlist: {e}"))?;
    let netlist_sha = sha_file(&net_path)?;
    let net = parse_netlist(&so)
        .map_err(|e| format!("Arm A per-layer L={depth} netlist parse: {e}"))?;
    if net.layer_key_wires.len() != depth {
        return Err(format!(
            "Arm A per-layer L={depth} key input count {} != {depth}",
            net.layer_key_wires.len()
        ));
    }
    let net_json = parse_json(&so)?;
    let f0 = net_json
        .get("functions")
        .and_then(|x| x.as_arr())
        .and_then(|a| a.first())
        .ok_or("missing function in per-layer net json")?;
    let gc = f0.get("gate_counts").ok_or("missing gate_counts")?;
    let cnot = gc.get("cnot").and_then(|x| x.as_i64()).unwrap_or(-1);
    let toffoli = gc.get("toffoli").and_then(|x| x.as_i64()).unwrap_or(-1);
    let not = gc.get("not").and_then(|x| x.as_i64()).unwrap_or(-1);
    let bits = net_json.get("bits").and_then(|x| x.as_i64()).unwrap_or(-1);
    let garbage_bits_max = net.garbage_bits_max;
    let landauer_floor_joules = net.landauer;
    if bits != 64 || garbage_bits_max != 0 || landauer_floor_joules != 0.0 {
        return Err(format!("Arm A per-layer L={depth} width/erasure gate failed"));
    }

    // therm --json
    let (ok, so, se) = run_cmd(coyote, &["therm".into(), src_str.clone(), "--json".into()])?;
    let therm_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.therm.log")), &therm_log)?;
    let tj = parse_json(&so).map_err(|e| format!("per-layer therm JSON L={depth}: {e} ({so})"))?;
    let measured = tj
        .get("claim")
        .and_then(|c| c.get("measured"))
        .ok_or("per-layer therm missing measured")?;
    let therm_garbage = measured.get("garbage_bits").and_then(|x| x.as_i64()).unwrap_or(-1);
    let therm_landauer = measured
        .get("landauer_floor_joules")
        .and_then(|x| x.as_f64())
        .unwrap_or(-1.0);
    let therm_verdict_pass = ok && tj.get("verdict").and_then(|x| x.as_str()) == Some("pass");
    if !therm_verdict_pass || therm_garbage != 0 || therm_landauer != 0.0 {
        return Err(format!("Arm A per-layer L={depth} therm gate failed: {therm_log}"));
    }

    // prove per-layer-keyed Arm A function + C11 verification
    let proof_path = proof_dir.join(format!("armA_L{depth}.proof.json"));
    let proof_str = proof_path.to_string_lossy().to_string();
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
    let prove_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.prove.log")), &prove_log)?;
    let prove_pass = ok
        && so.contains("machine-checked for all inputs")
        && so.contains("theorem equiv_forward")
        && so.contains("theorem reversing_restores_every_wire");
    let prove_equiv_forward = so.contains("theorem equiv_forward");
    let prove_reversing = so.contains("theorem reversing_restores_every_wire");
    if !prove_pass {
        return Err(format!("Arm A per-layer L={depth} prove failed: {prove_log}"));
    }
    let proof_sha = sha_file(&proof_path)?;
    let (ok, so, se) = run_cmd(c11, &[proof_str.clone()])?;
    let c11_log = format!("STDOUT:\n{so}\nSTDERR:\n{se}");
    write_log(&log_dir.join(format!("armA_L{depth}.verify_proof.log")), &c11_log)?;
    let c11_pass = ok
        && so.contains("PASS verify_proof")
        && so.contains("gate")
        && so.contains("valid involutions");
    if !c11_pass {
        return Err(format!(
            "Arm A per-layer L={depth} standalone C11 proof check failed: {c11_log}"
        ));
    }
    progress(&format!(
        "Arm A per-layer-keyed gate PASS L={depth} keys={depth} gates={} cnot={} toffoli={} not={} revcheck tol0 max_diff=0 garbage=0 landauer=0 prove=PASS c11=PASS proof_sha256={}",
        net.coyote_gate_count, cnot, toffoli, not, proof_sha
    ));

    let receipt = GateReceipt {
        depth,
        source_path: src_path
            .strip_prefix(out_dir)
            .unwrap_or(&src_path)
            .to_string_lossy()
            .to_string(),
        source_sha256: src_sha,
        netlist_path: net_path
            .strip_prefix(out_dir)
            .unwrap_or(&net_path)
            .to_string_lossy()
            .to_string(),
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
        prove_pass,
        prove_equiv_forward,
        prove_reversing,
        proof_path: proof_path
            .strip_prefix(out_dir)
            .unwrap_or(&proof_path)
            .to_string_lossy()
            .to_string(),
        proof_sha256: proof_sha,
        c11_pass,
        revcheck_log,
        therm_log,
        prove_log,
        c11_log,
    };
    Ok((receipt, net))
}

// -------------------------- main experiment --------------------------

struct ConfigRow {
    control: &'static str,
    arm: &'static str,
    depth: usize,
    seed_index: usize,
    seed: u64,
    theta: u64,
    steps: usize,
    raw: FisherRaw,
    entries: Vec<DiagEntry>,
    metrics: SummaryMetrics,
    emitted_target: i64,
    actual_gate_budget: i64,
    gate_count_residual_bits: i64,
    gf2_rank: Option<usize>,
}

fn seed_theta(seed: u64) -> u64 {
    let mut s = seed ^ 0xa5a5a5a5a5a5a5a5;
    let t = splitmix64(&mut s);
    if t == 0 { 0x9e3779b97f4a7c15 } else { t }
}

fn build_probes() -> Vec<Vec<u64>> {
    let mut all = Vec::new();
    for &seed in SEEDS.iter() {
        let mut ps = Vec::with_capacity(M);
        for m in 0..M {
            let mut q = seed ^ 0x9e3779b97f4a7c15u64.wrapping_mul((m as u64) + 1);
            let x = splitmix64(&mut q);
            ps.push(x);
        }
        all.push(ps);
    }
    all
}

fn write_probe_table(path: &Path, probes: &[Vec<u64>]) -> Result<(), String> {
    let mut s = String::from("seed_index\tseed_hex\tprobe_index\tprobe_hex\n");
    for (si, ps) in probes.iter().enumerate() {
        for (m, &x) in ps.iter().enumerate() {
            s.push_str(&format!(
                "{}\t{}\t{}\t{}\n",
                si,
                hex64(SEEDS[si]),
                m,
                hex64(x)
            ));
        }
    }
    fs::write(path, s).map_err(|e| format!("write probes: {e}"))
}

fn write_file_hash_manifest(root: &Path) -> Result<Vec<(String, String)>, String> {
    let mut files = Vec::new();
    walk_files(root, root, &mut files)?;
    files.sort();
    let mut manifest = String::new();
    let mut listed = Vec::new();
    for rel in files {
        if rel == "SHA256SUMS" {
            continue;
        }
        let p = root.join(&rel);
        let h = sha_file(&p)?;
        manifest.push_str(&format!("{}  {}\n", h, rel));
        listed.push((rel, h));
    }
    fs::write(root.join("SHA256SUMS"), manifest).map_err(|e| format!("write SHA256SUMS: {e}"))?;
    Ok(listed)
}

fn walk_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
    let rd = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    for ent in rd {
        let ent = ent.map_err(|e| e.to_string())?;
        let p = ent.path();
        if p.is_dir() {
            walk_files(root, &p, out)?;
        } else {
            let rel = p.strip_prefix(root).map_err(|e| e.to_string())?;
            out.push(rel.to_string_lossy().to_string());
        }
    }
    Ok(())
}

fn verify_artifacts(root: &Path) -> Result<(), String> {
    let manifest_path = root.join("SHA256SUMS");
    let manifest = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("read {}: {e}", manifest_path.display()))?;
    if manifest.trim().is_empty() {
        return Err("SHA256SUMS empty".into());
    }
    let mut count = 0usize;
    for line in manifest.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        let (hash, rel) = line
            .split_once("  ")
            .ok_or_else(|| format!("bad SHA256SUMS line: {line}"))?;
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("bad SHA256SUMS hash: {line}"));
        }
        let p = root.join(rel);
        let actual = sha_file(&p).map_err(|e| format!("manifest file {rel}: {e}"))?;
        if actual != hash {
            return Err(format!("SHA-256 mismatch for {rel}: manifest={hash} actual={actual}"));
        }
        count += 1;
    }
    if count == 0 {
        return Err("SHA256SUMS has no entries".into());
    }
    // Reconcile receipt digests with the actual artifact files they name.
    let receipts_text = fs::read_to_string(root.join("receipts.json"))
        .map_err(|e| format!("receipts.json: {e}"))?;
    let rj = parse_json(&receipts_text)?;
    let dg = rj.get("digests").ok_or("receipts missing digests")?;
    let check_digest = |key: &str, rel: &str| -> Result<(), String> {
        let claimed = dg
            .get(key)
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("receipts missing {key}"))?;
        let actual = sha_file(&root.join(rel))?;
        if claimed != actual {
            return Err(format!("receipt digest mismatch for {key} ({rel})"));
        }
        Ok(())
    };
    check_digest("full_diagonals_json_sha256", "diagonals.json")?;
    check_digest("summary_json_sha256", "summary.json")?;
    check_digest("probe_table_sha256", "probes.tsv")?;
    let nl = dg.get("netlist_sha256").ok_or("receipts missing netlist_sha256")?;
    if let J::Obj(kv) = nl {
        if kv.is_empty() {
            return Err("receipts netlist_sha256 empty".into());
        }
        for (k, v) in kv {
            let h = v.as_str().ok_or("receipt netlist hash not string")?;
            let rel = format!("netlists/armA_{}.net.json", k);
            let actual = sha_file(&root.join(&rel))?;
            if actual != h {
                return Err(format!("receipt netlist digest mismatch for {k}"));
            }
        }
    } else {
        return Err("receipts netlist_sha256 not object".into());
    }
    // Fail-closed structured verification of summary and full Fisher JSON.
    let summary_text = fs::read_to_string(root.join("summary.json"))
        .map_err(|e| format!("summary.json: {e}"))?;
    let sj = parse_json(&summary_text)?;
    let protocol = sj.get("protocol").ok_or("summary missing protocol")?;
    if protocol.get("threshold").and_then(|x| x.as_i64()) != Some(100) {
        return Err("summary threshold != 100".into());
    }
    if sj.get("arm_b_collision_total").and_then(|x| x.as_i64()).unwrap_or(0) <= 0 {
        return Err("summary arm_b_collision_total <= 0".into());
    }
    let happy = sj.get("happy_checks").ok_or("summary missing happy_checks")?;
    if happy.get("tensors").and_then(|x| x.as_i64()) != Some(6)
        || happy.get("boundary_qubits").and_then(|x| x.as_i64()) != Some(20)
        || happy.get("bulk_qubits").and_then(|x| x.as_i64()) != Some(6)
        || happy.get("stabilizer_generators").and_then(|x| x.as_i64()) != Some(26)
        || happy.get("stabilizer_rank").and_then(|x| x.as_i64()) != Some(26)
        || happy.get("gf2_encoding_matrix_rank").and_then(|x| x.as_i64()) != Some(64)
        || happy.get("affine_check").and_then(|x| x.as_i64()) != Some(1)
    {
        return Err("summary happy_checks failed".into());
    }
    let receipts_json = sj
        .get("gate_receipts")
        .and_then(|x| x.as_arr())
        .ok_or("summary missing gate_receipts")?;
    if receipts_json.len() != 8 {
        return Err("summary gate_receipts length != 8".into());
    }
    for g in receipts_json {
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
            && g.get("c11_verify_pass").and_then(|x| x.as_bool()) == Some(true);
        if !ok {
            return Err("summary contains a failed fail-closed gate receipt".into());
        }
    }
    let full_text = fs::read_to_string(root.join("diagonals.json"))
        .map_err(|e| format!("diagonals.json: {e}"))?;
    let dj = parse_json(&full_text)?;
    let configs = dj
        .get("configs")
        .and_then(|x| x.as_arr())
        .ok_or("diagonals missing configs")?;
    if configs.len() != 2 * 3 * 8 * 5 {
        return Err(format!("diagonals config count {} != 240", configs.len()));
    }
    for c in configs {
        let diag = c
            .get("diagonal_sorted")
            .and_then(|x| x.as_arr())
            .ok_or("config missing diagonal_sorted")?;
        if diag.len() != 64 {
            return Err("diagonal_sorted length != 64".into());
        }
        for e in diag {
            if e.get("delta_sq_sum").and_then(|x| x.as_i64()).unwrap_or(0) <= 0 {
                return Err("diagonal entry delta_sq_sum <= 0".into());
            }
        }
    }
    Ok(())
}

// -------------------------- per-layer key flip sweep --------------------------

const TOGGLE_ARMS: [&str; 3] = [
    "armA_reversible",
    "armB_irreversible",
    "armC_happy_gf2",
];

#[derive(Clone)]
struct ToggleCoord {
    layer: usize,
    bit: u32,
    score: u64,
}

#[derive(Clone)]
struct ToggleSeedResult {
    arm: &'static str,
    depth: usize,
    seed_index: usize,
    seed: u64,
    theta: u64,
    coordinate_count: usize,
    top_count: usize,
    bottom_count: usize,
    zero_count: usize,
    top_sum: u64,
    bottom_sum: u64,
    t1: Iv,
    t3: Iv,
    ratio: Option<Iv>,
    status: &'static str,
    entries: Vec<ToggleCoord>,
}

// Evaluate the lowered per-layer-keyed Arm A netlist for all 64*L coordinates
// in one bit-sliced pass per probe. Column 0 is the unperturbed forward pass;
// column 1 + l*64 + b is the pass with key bit b of layer key theta_l flipped.
fn toggle_coordinates_layered_netlist(
    net: &Netlist,
    probes: &[u64],
    theta: u64,
    depth: usize,
) -> Result<Vec<ToggleCoord>, String> {
    if net.layer_key_wires.len() != depth {
        return Err(format!(
            "per-layer netlist has {} key wires, expected {depth}",
            net.layer_key_wires.len()
        ));
    }
    let n_coords = 64 * depth;
    let total_bits = 1 + n_coords;
    let limbs = (total_bits + 63) / 64;
    let mut scores = vec![0u64; n_coords];
    let mut wires = vec![0u64; net.wires * limbs];
    let mut d = vec![0u16; n_coords];
    for &x in probes {
        wires.fill(0);
        d.fill(0);
        // State input bits: baseline and all perturbation columns carry x.
        for b in 0..64 {
            if (x >> b) & 1 != 0 {
                let base = (net.st_wire + b) * limbs;
                for k in 0..limbs {
                    wires[base + k] = u64::MAX;
                }
            }
        }
        // Per-layer key inputs: theta_l bit b has baseline value from theta,
        // and is inverted only in its coordinate column (1 + l*64 + b).
        for l in 0..depth {
            let kw = net.layer_key_wires[l];
            for b in 0..64usize {
                let base_bit = ((theta >> b) & 1) != 0;
                let col = 1 + l * 64 + b;
                let wbase = (kw + b) * limbs;
                if base_bit {
                    for k in 0..limbs {
                        wires[wbase + k] = u64::MAX;
                    }
                    wires[wbase + col / 64] &= !(1u64 << (col % 64));
                } else {
                    wires[wbase + col / 64] |= 1u64 << (col % 64);
                }
            }
        }
        for g in &net.gates {
            match *g {
                Gate::Not(t) => {
                    let tb = t * limbs;
                    for k in 0..limbs {
                        wires[tb + k] = !wires[tb + k];
                    }
                }
                Gate::Cnot(c, t) => {
                    let cb = c * limbs;
                    let tb = t * limbs;
                    for k in 0..limbs {
                        wires[tb + k] ^= wires[cb + k];
                    }
                }
                Gate::Toffoli(a, b, t) => {
                    let ab = a * limbs;
                    let bb = b * limbs;
                    let tb = t * limbs;
                    for k in 0..limbs {
                        wires[tb + k] ^= wires[ab + k] & wires[bb + k];
                    }
                }
            }
        }
        let mut y0 = 0u64;
        for b in 0..64 {
            let wb = (net.out_wire + b) * limbs;
            let base = (wires[wb] & 1) != 0;
            if base {
                y0 |= 1u64 << b;
            }
            for c in 0..n_coords {
                let pos = c + 1;
                let bit = ((wires[wb + pos / 64] >> (pos % 64)) & 1) != 0;
                if bit != base {
                    d[c] += 1;
                }
            }
        }
        let expected = eval_a(x, theta, depth);
        if y0 != expected {
            return Err(format!(
                "per-layer-keyed Arm A netlist baseline mismatch depth {depth}: {:016x} vs {:016x}",
                y0, expected
            ));
        }
        for c in 0..n_coords {
            let dd = d[c] as u64;
            scores[c] += dd * dd;
        }
    }
    let mut out = Vec::with_capacity(n_coords);
    for l in 0..depth {
        for b in 0..64u32 {
            out.push(ToggleCoord {
                layer: l,
                bit: b,
                score: scores[l * 64 + b as usize],
            });
        }
    }
    Ok(out)
}

fn toggle_coordinates(
    arm: &'static str,
    happy: &HappyNetwork,
    probes: &[u64],
    theta: u64,
    depth: usize,
) -> Vec<ToggleCoord> {
    let mut y0s = Vec::with_capacity(probes.len());
    for &x in probes {
        let y0 = match arm {
            "armA_reversible" => eval_a(x, theta, depth),
            "armB_irreversible" => eval_b(x, theta, depth),
            "armC_happy_gf2" => happy.eval(x, theta, depth),
            _ => unreachable!(),
        };
        y0s.push(y0);
    }
    let mut out = Vec::with_capacity(64 * depth);
    for l in 0..depth {
        for b in 0..64u32 {
            let mut sum = 0u64;
            for (mi, &x) in probes.iter().enumerate() {
                let y1 = match arm {
                    "armA_reversible" => eval_a_toggle(x, theta, depth, l, b),
                    "armB_irreversible" => eval_b_toggle(x, theta, depth, l, b),
                    "armC_happy_gf2" => happy.eval_toggle(x, theta, depth, l, b),
                    _ => unreachable!(),
                };
                let d = (y0s[mi] ^ y1).count_ones() as u64;
                sum += d * d;
            }
            out.push(ToggleCoord { layer: l, bit: b, score: sum });
        }
    }
    out
}

fn summarize_toggle(
    mut coords: Vec<ToggleCoord>,
    arm: &'static str,
    depth: usize,
    seed_index: usize,
    seed: u64,
    theta: u64,
) -> Result<ToggleSeedResult, String> {
    let n = coords.len();
    if n != 64 * depth {
        return Err(format!("toggle coordinate count {n} != {}", 64 * depth));
    }
    coords.sort_by(|a, b| {
        a.score
            .cmp(&b.score)
            .then(a.layer.cmp(&b.layer))
            .then(a.bit.cmp(&b.bit))
    });
    let bottom_count = n / 2;
    // Ceiling of 1% of entries, with a minimum of one entry.
    let top_count = ((n + 99) / 100).max(1);
    let zero_count = coords.iter().filter(|c| c.score == 0).count();
    let bottom_sum: u64 = coords[..bottom_count].iter().map(|c| c.score).sum();
    let top_sum: u64 = coords[n - top_count..].iter().map(|c| c.score).sum();
    let t1 = Iv::from_i128(top_sum as i128).div_small(top_count as u32);
    let t3 = Iv::from_i128(bottom_sum as i128).div_small(bottom_count as u32);
    let (ratio, status) = if bottom_sum == 0 {
        (None, "undefined_t3_zero")
    } else {
        (Some(t1.div_pos(&t3)), "defined")
    };
    Ok(ToggleSeedResult {
        arm,
        depth,
        seed_index,
        seed,
        theta,
        coordinate_count: n,
        top_count,
        bottom_count,
        zero_count,
        top_sum,
        bottom_sum,
        t1,
        t3,
        ratio,
        status,
        entries: coords,
    })
}

fn opt_iv_json(iv: &Option<Iv>) -> String {
    match iv {
        Some(x) => x.to_json_fields(),
        None => "null".to_string(),
    }
}

fn toggle_seed_compact_json(r: &ToggleSeedResult) -> String {
    format!(
        "{{\"seed_index\":{},\"seed\":\"{}\",\"theta\":\"{}\",\"coordinate_count\":{},\"zero_count\":{},\"zero_fraction_gt_half\":{},\"top_count\":{},\"bottom_count\":{},\"top_sum\":{},\"bottom_sum\":{},\"t1\":{},\"t3\":{},\"t1_t3_status\":\"{}\",\"t1_t3\":{},\"t1_t3_undefined_reason\":{}}}",
        r.seed_index,
        hex64(r.seed),
        hex64(r.theta),
        r.coordinate_count,
        r.zero_count,
        r.zero_count * 2 > r.coordinate_count,
        r.top_count,
        r.bottom_count,
        r.top_sum,
        r.bottom_sum,
        r.t1.to_json_fields(),
        r.t3.to_json_fields(),
        r.status,
        opt_iv_json(&r.ratio),
        if r.ratio.is_none() {
            "\"T3 == 0; T1/T3 is undefined (no epsilon substitution, no zero clamp)\"".to_string()
        } else {
            "null".to_string()
        },
    )
}

fn toggle_scores_json(results: &[ToggleSeedResult]) -> String {
    let mut s = String::new();
    s.push_str("{\n");
    s.push_str("\"schema\":\"orbit-rev.fisher-per-layer-toggle-scores/1\",\n");
    s.push_str("\"width_bits\":64,\"key_bits\":64,\"probe_count_per_seed\":1000,\"seed_count\":5,\n");
    s.push_str(&format!("\"depths\":{:?},\n", DEPTHS));
    s.push_str("\"arms\":[\"armA_reversible\",\"armB_irreversible\",\"armC_happy_gf2\"],\n");
    s.push_str("\"score_definition\":\"score(l,b) = sum_m popcount(y(theta_l = theta xor e_b at layer l, other layers baseline theta, x_m) xor y(theta, x_m))^2, exact integer\",\n");
    s.push_str("\"configs\":[\n");
    for (ri, r) in results.iter().enumerate() {
        if ri > 0 {
            s.push_str(",\n");
        }
        s.push_str(&format!(
            "{{\"arm\":\"{}\",\"depth\":{},\"seed_index\":{},\"seed\":\"{}\",\"theta\":\"{}\",\"coordinate_count\":{},\"top_count\":{},\"bottom_count\":{},\"zero_count\":{},\"top_sum\":{},\"bottom_sum\":{},\"t1_t3_status\":\"{}\",\"t1_t3\":{},\"t1_t3_undefined_reason\":{},\"t1\":{},\"t3\":{},\"entries\":[",
            r.arm,
            r.depth,
            r.seed_index,
            hex64(r.seed),
            hex64(r.theta),
            r.coordinate_count,
            r.top_count,
            r.bottom_count,
            r.zero_count,
            r.top_sum,
            r.bottom_sum,
            r.status,
            opt_iv_json(&r.ratio),
            if r.ratio.is_none() {
                "\"T3 == 0; T1/T3 is undefined (no epsilon substitution, no zero clamp)\""
            } else {
                "null"
            },
            r.t1.to_json_fields(),
            r.t3.to_json_fields(),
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

fn gate_receipts_json(receipts: &[GateReceipt]) -> String {
    let mut s = String::from("[\n");
    for (i, r) in receipts.iter().enumerate() {
        if i > 0 {
            s.push_str(",\n");
        }
        s.push_str(&format!(
            "{{\"depth\":{},\"source\":\"{}\",\"source_sha256\":\"{}\",\"netlist\":\"{}\",\"netlist_sha256\":\"{}\",\"coyote_netlist_sha256\":\"{}\",\"wires\":{},\"bits\":{},\"gates\":{},\"cnot\":{},\"toffoli\":{},\"not\":{},\"revcheck_pass\":{},\"max_diff_zero\":{},\"garbage_bits_max\":{},\"landauer_floor_joules\":{},\"therm_garbage_bits\":{},\"therm_landauer_floor_joules\":{},\"therm_verdict_pass\":{},\"prove_pass\":{},\"prove_equiv_forward\":{},\"prove_reversing_restores_every_wire\":{},\"proof_path\":\"{}\",\"proof_sha256\":\"{}\",\"c11_verify_pass\":{}}}",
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
            r.prove_pass,
            r.prove_equiv_forward,
            r.prove_reversing,
            r.proof_path,
            r.proof_sha256,
            r.c11_pass,
        ));
    }
    s.push_str("\n]");
    s
}

const REFERENCE_COMMIT: &str = "1a846d0";
const REFERENCE_TOGGLE_SCORES_SHA256: &str =
    "4548de26e7a35674221d50a00c4d885056a135259404ca69b96525a07c2aa829";
const REFERENCE_ARM_A_L20_GEO_LO: &str = "6.1952980487759742e0";
const REFERENCE_ARM_A_L20_GEO_HI: &str = "6.1952980487759743e0";
const REFERENCE_ARM_A_L20_RANGE_LO: &str = "5.8690145894313320e0";
const REFERENCE_ARM_A_L20_RANGE_HI: &str = "6.5910781506761944e0";

struct ToggleAgg {
    arm: &'static str,
    depth: usize,
    coordinate_count: usize,
    top_count: usize,
    bottom_count: usize,
    defined_count: usize,
    zero_count_total: u64,
    zero_count_by_seed: Vec<usize>,
    zero_fraction_gt_half_all_seeds: bool,
    zero_fraction_gt_half_any_seed: bool,
    geometric_mean: Option<Iv>,
    range: Option<Iv>,
}

fn build_toggle_aggs(results: &[ToggleSeedResult]) -> Result<Vec<ToggleAgg>, String> {
    let mut aggs = Vec::new();
    for &arm in TOGGLE_ARMS.iter() {
        for &depth in DEPTHS.iter() {
            let sel: Vec<&ToggleSeedResult> = results
                .iter()
                .filter(|r| r.arm == arm && r.depth == depth)
                .collect();
            if sel.len() != SEEDS.len() {
                return Err(format!("toggle aggregation missing seeds arm={arm} depth={depth}"));
            }
            let defined: Vec<&Iv> = sel.iter().filter_map(|r| r.ratio.as_ref()).collect();
            let defined_count = defined.len();
            let (geometric_mean, range) = if defined_count == SEEDS.len() {
                let mut prod = Iv::one();
                for r in &defined {
                    prod = prod.mul(r);
                }
                let geo = nth_root_interval(&prod, SEEDS.len() as u32);
                let mut min_lo = defined[0].lo.clone();
                let mut max_hi = defined[0].hi.clone();
                for r in defined.iter().skip(1) {
                    if r.lo.cmp_val(&min_lo) == Ordering::Less {
                        min_lo = r.lo.clone();
                    }
                    if r.hi.cmp_val(&max_hi) == Ordering::Greater {
                        max_hi = r.hi.clone();
                    }
                }
                (Some(geo), Some(Iv::new(min_lo, max_hi)))
            } else {
                (None, None)
            };
            let zero_count_by_seed: Vec<usize> = sel.iter().map(|r| r.zero_count).collect();
            aggs.push(ToggleAgg {
                arm,
                depth,
                coordinate_count: sel[0].coordinate_count,
                top_count: sel[0].top_count,
                bottom_count: sel[0].bottom_count,
                defined_count,
                zero_count_total: zero_count_by_seed.iter().map(|&z| z as u64).sum(),
                zero_fraction_gt_half_all_seeds: sel
                    .iter()
                    .all(|r| r.zero_count * 2 > r.coordinate_count),
                zero_fraction_gt_half_any_seed: sel
                    .iter()
                    .any(|r| r.zero_count * 2 > r.coordinate_count),
                zero_count_by_seed,
                geometric_mean,
                range,
            });
        }
    }
    Ok(aggs)
}

fn verify_toggle_artifacts(root: &Path) -> Result<(), String> {
    let manifest_path = root.join("SHA256SUMS");
    let manifest = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("read {}: {e}", manifest_path.display()))?;
    if manifest.trim().is_empty() {
        return Err("toggle SHA256SUMS empty".into());
    }
    let mut count = 0usize;
    for line in manifest.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        let (hash, rel) = line
            .split_once("  ")
            .ok_or_else(|| format!("bad toggle SHA256SUMS line: {line}"))?;
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("bad toggle SHA256SUMS hash: {line}"));
        }
        let p = root.join(rel);
        let actual = sha_file(&p).map_err(|e| format!("toggle manifest file {rel}: {e}"))?;
        if actual != hash {
            return Err(format!(
                "toggle SHA-256 mismatch for {rel}: manifest={hash} actual={actual}"
            ));
        }
        count += 1;
    }
    if count == 0 {
        return Err("toggle SHA256SUMS has no entries".into());
    }
    let receipts_text = fs::read_to_string(root.join("receipts.json"))
        .map_err(|e| format!("toggle receipts.json: {e}"))?;
    let rj = parse_json(&receipts_text)?;
    let dg = rj.get("digests").ok_or("toggle receipts missing digests")?;
    let check_digest = |key: &str, rel: &str| -> Result<(), String> {
        let claimed = dg
            .get(key)
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("toggle receipts missing {key}"))?;
        let actual = sha_file(&root.join(rel))?;
        if claimed != actual {
            return Err(format!("toggle receipt digest mismatch for {key} ({rel})"));
        }
        Ok(())
    };
    check_digest("full_toggle_scores_json_sha256", "toggle_scores.json")?;
    check_digest("summary_json_sha256", "summary.json")?;
    check_digest("probe_table_sha256", "probes.tsv")?;
    let scores_actual = sha_file(&root.join("toggle_scores.json"))?;
    if scores_actual != REFERENCE_TOGGLE_SCORES_SHA256 {
        return Err(format!(
            "toggle_scores.json differs from reference commit {REFERENCE_COMMIT}: {scores_actual} != {REFERENCE_TOGGLE_SCORES_SHA256}"
        ));
    }
    let nl = dg
        .get("netlist_sha256")
        .ok_or("toggle receipts missing netlist_sha256")?;
    if let J::Obj(kv) = nl {
        if kv.is_empty() {
            return Err("toggle receipts netlist_sha256 empty".into());
        }
        for (k, v) in kv {
            let h = v.as_str().ok_or("toggle receipt netlist hash not string")?;
            let rel = format!("netlists/armA_{}.net.json", k);
            let actual = sha_file(&root.join(&rel))?;
            if actual != h {
                return Err(format!("toggle receipt netlist digest mismatch for {k}"));
            }
        }
    } else {
        return Err("toggle receipts netlist_sha256 not object".into());
    }
    let proofs = dg
        .get("proof_sha256")
        .ok_or("toggle receipts missing proof_sha256")?;
    if let J::Obj(kv) = proofs {
        if kv.is_empty() {
            return Err("toggle receipts proof_sha256 empty".into());
        }
        for (k, v) in kv {
            let h = v.as_str().ok_or("toggle receipt proof hash not string")?;
            let rel = format!("proofs/armA_{k}.proof.json");
            let actual = sha_file(&root.join(&rel))?;
            if actual != h {
                return Err(format!("toggle receipt proof digest mismatch for {k}"));
            }
        }
    } else {
        return Err("toggle receipts proof_sha256 not object".into());
    }

    let summary_text = fs::read_to_string(root.join("summary.json"))
        .map_err(|e| format!("toggle summary.json: {e}"))?;
    let sj = parse_json(&summary_text)?;
    let protocol = sj.get("protocol").ok_or("toggle summary missing protocol")?;
    if protocol.get("width_bits").and_then(|x| x.as_i64()) != Some(64)
        || protocol.get("key_bits").and_then(|x| x.as_i64()) != Some(64)
        || protocol.get("probe_count_per_seed").and_then(|x| x.as_i64()) != Some(1000)
        || protocol.get("seed_count").and_then(|x| x.as_i64()) != Some(5)
    {
        return Err("toggle summary protocol mismatch".into());
    }
    let reference = sj.get("reference").ok_or("toggle summary missing reference")?;
    if reference.get("commit").and_then(|x| x.as_str()) != Some(REFERENCE_COMMIT)
        || reference.get("toggle_scores_sha256").and_then(|x| x.as_str())
            != Some(REFERENCE_TOGGLE_SCORES_SHA256)
        || reference.get("byte_exact_match").and_then(|x| x.as_bool()) != Some(true)
    {
        return Err("toggle summary reference assertion mismatch".into());
    }
    let receipts_json = sj
        .get("gate_receipts")
        .and_then(|x| x.as_arr())
        .ok_or("toggle summary missing gate_receipts")?;
    if receipts_json.len() != 8 {
        return Err("toggle summary gate_receipts length != 8".into());
    }
    for g in receipts_json {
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
            && g.get("c11_verify_pass").and_then(|x| x.as_bool()) == Some(true);
        if !ok {
            return Err("toggle summary contains a failed fail-closed gate receipt".into());
        }
        let proof_rel = g
            .get("proof_path")
            .and_then(|x| x.as_str())
            .ok_or("toggle gate receipt missing proof_path")?;
        let proof_claim = g
            .get("proof_sha256")
            .and_then(|x| x.as_str())
            .ok_or("toggle gate receipt missing proof_sha256")?;
        let proof_actual = sha_file(&root.join(proof_rel))?;
        if proof_actual != proof_claim {
            return Err(format!(
                "toggle gate receipt proof digest mismatch for {proof_rel}"
            ));
        }
    }
    let l20 = sj.get("l20_report").ok_or("toggle summary missing l20_report")?;
    let l20_arms = l20
        .get("arms")
        .and_then(|x| x.as_arr())
        .ok_or("toggle l20_report missing arms")?;
    if l20_arms.len() != 3 {
        return Err("toggle l20_report arms length != 3".into());
    }
    for a in l20_arms {
        let name = a.get("arm").and_then(|x| x.as_str()).ok_or("l20 arm name")?;
        if !TOGGLE_ARMS.contains(&name) {
            return Err(format!("toggle l20 unknown arm {name}"));
        }
        let st = a.get("t1_t3_status").and_then(|x| x.as_str()).ok_or("l20 status")?;
        let geo = a.get("geometric_mean").ok_or("l20 missing geometric_mean")?;
        if st == "defined" {
            if !matches!(geo, J::Obj(_)) {
                return Err("toggle l20 defined but geometric_mean not interval".into());
            }
        } else if st != "undefined" || !matches!(geo, J::Null) {
            return Err("toggle l20 undefined but geometric_mean not null".into());
        }
        if a.get("zero_count_by_seed")
            .and_then(|x| x.as_arr())
            .map(|v| v.len())
            != Some(5)
        {
            return Err("toggle l20 zero_count_by_seed length != 5".into());
        }
    }

    let scores_text = fs::read_to_string(root.join("toggle_scores.json"))
        .map_err(|e| format!("toggle_scores.json: {e}"))?;
    let sc = parse_json(&scores_text)?;
    let configs = sc
        .get("configs")
        .and_then(|x| x.as_arr())
        .ok_or("toggle_scores missing configs")?;
    if configs.len() != 3 * 8 * 5 {
        return Err(format!("toggle config count {} != 120", configs.len()));
    }
    for c in configs {
        let depth = c.get("depth").and_then(|x| x.as_i64()).ok_or("toggle cfg depth")? as usize;
        let n_expected = 64 * depth;
        if c.get("coordinate_count").and_then(|x| x.as_i64()) != Some(n_expected as i64) {
            return Err("toggle cfg coordinate_count mismatch".into());
        }
        let top_count = ((n_expected + 99) / 100).max(1);
        let bottom_count = n_expected / 2;
        if c.get("top_count").and_then(|x| x.as_i64()) != Some(top_count as i64)
            || c.get("bottom_count").and_then(|x| x.as_i64()) != Some(bottom_count as i64)
        {
            return Err("toggle cfg tier counts mismatch".into());
        }
        let entries = c
            .get("entries")
            .and_then(|x| x.as_arr())
            .ok_or("toggle cfg missing entries")?;
        if entries.len() != n_expected {
            return Err(format!("toggle cfg entries {} != {n_expected}", entries.len()));
        }
        let mut prev = -1i64;
        let mut zero_count = 0i64;
        let mut top_sum = 0i64;
        let mut bottom_sum = 0i64;
        for (idx, e) in entries.iter().enumerate() {
            let score = e.get("score").and_then(|x| x.as_i64()).ok_or("toggle entry score")?;
            if score < 0 || score < prev {
                return Err("toggle entries not sorted ascending / negative".into());
            }
            if e.get("rank").and_then(|x| x.as_i64()) != Some((idx + 1) as i64) {
                return Err("toggle entry rank mismatch".into());
            }
            prev = score;
            if score == 0 {
                zero_count += 1;
            }
            if idx < bottom_count {
                bottom_sum += score;
            }
            if idx >= n_expected - top_count {
                top_sum += score;
            }
        }
        if c.get("zero_count").and_then(|x| x.as_i64()) != Some(zero_count)
            || c.get("top_sum").and_then(|x| x.as_i64()) != Some(top_sum)
            || c.get("bottom_sum").and_then(|x| x.as_i64()) != Some(bottom_sum)
        {
            return Err("toggle cfg aggregate mismatch versus entries".into());
        }
        let status = c
            .get("t1_t3_status")
            .and_then(|x| x.as_str())
            .ok_or("toggle cfg t1_t3_status")?;
        let ratio = c.get("t1_t3").ok_or("toggle cfg missing t1_t3")?;
        if bottom_sum == 0 {
            if status != "undefined_t3_zero" || !matches!(ratio, J::Null) {
                return Err("toggle cfg T3==0 not recorded as undefined".into());
            }
        } else if status != "defined" || !matches!(ratio, J::Obj(_)) {
            return Err("toggle cfg T3>0 not recorded as defined interval".into());
        }
    }

    // Cross-check compact summary seed rows against full score configs.
    let by_arm_depth = sj
        .get("by_arm_depth")
        .and_then(|x| x.as_arr())
        .ok_or("toggle summary missing by_arm_depth")?;
    if by_arm_depth.len() != 24 {
        return Err("toggle by_arm_depth length != 24".into());
    }
    for row in by_arm_depth {
        let arm = row.get("arm").and_then(|x| x.as_str()).ok_or("agg arm")?;
        let depth = row.get("depth").and_then(|x| x.as_i64()).ok_or("agg depth")?;
        let seeds = row
            .get("seeds")
            .and_then(|x| x.as_arr())
            .ok_or("agg missing seeds")?;
        if seeds.len() != 5 {
            return Err("agg seeds length != 5".into());
        }
        for sr in seeds {
            let si = sr.get("seed_index").and_then(|x| x.as_i64()).ok_or("seed idx")?;
            let z = sr.get("zero_count").and_then(|x| x.as_i64()).ok_or("seed zero_count")?;
            let ts = sr.get("top_sum").and_then(|x| x.as_i64()).ok_or("seed top_sum")?;
            let bs = sr.get("bottom_sum").and_then(|x| x.as_i64()).ok_or("seed bottom_sum")?;
            let found = configs.iter().find(|c| {
                c.get("arm").and_then(|x| x.as_str()) == Some(arm)
                    && c.get("depth").and_then(|x| x.as_i64()) == Some(depth)
                    && c.get("seed_index").and_then(|x| x.as_i64()) == Some(si)
            });
            let c = found.ok_or("summary seed missing matching score config")?;
            if c.get("zero_count").and_then(|x| x.as_i64()) != Some(z)
                || c.get("top_sum").and_then(|x| x.as_i64()) != Some(ts)
                || c.get("bottom_sum").and_then(|x| x.as_i64()) != Some(bs)
            {
                return Err("summary seed row differs from score config".into());
            }
        }
    }
    Ok(())
}

fn run_toggle_experiment(out_dir: PathBuf, coyote: &str, c11: &str) -> Result<(), String> {
    if out_dir.exists() {
        fs::remove_dir_all(&out_dir).map_err(|e| format!("clean toggle out dir: {e}"))?;
    }
    fs::create_dir_all(&out_dir).map_err(|e| format!("mkdir toggle out: {e}"))?;
    let out_dir = fs::canonicalize(&out_dir).map_err(|e| e.to_string())?;
    let transcript = |s: &str| {
        println!("{s}");
    };

    let happy = build_happy_network()?;
    if !happy.affine_check(seed_theta(SEEDS[0]), DEPTHS[DEPTHS.len() - 1]) {
        return Err("HaPPY GF(2) affine self-check failed in toggle sweep".into());
    }
    transcript(&format!(
        "HAPPY_EXACT network_tensors=6 boundary_qubits={} bulk_qubits={} stabilizer_generators={} rank={} encoder_rank={} h_rank={} affine_ok=1 topology={}",
        happy.boundary_pos.len(),
        happy.bulk_pos.len(),
        happy.gens.len(),
        happy.n,
        happy.encoder_rank,
        happy.h_rank,
        TOPOLOGY
    ));

    let probes = build_probes();
    let probe_path = out_dir.join("probes.tsv");
    write_probe_table(&probe_path, &probes)?;
    let probes_sha = sha_file(&probe_path)?;

    // Fail-closed: gate and prove every per-layer-keyed Arm A .cy source before any toggle row.
    let mut receipts = Vec::new();
    let mut nets: Vec<(usize, Netlist)> = Vec::new();
    for &depth in DEPTHS.iter() {
        let (rec, net) = gate_pipeline_per_layer(&out_dir, depth, coyote, c11, &transcript)?;
        receipts.push(rec);
        nets.push((depth, net));
    }
    transcript("FAIL_CLOSED Arm A per-layer-keyed revcheck/therm/rev_emit/prove/C11 all PASS before per-layer toggle rows");

    let mut results: Vec<ToggleSeedResult> = Vec::new();
    for &arm in TOGGLE_ARMS.iter() {
        for &depth in DEPTHS.iter() {
            let net = nets
                .iter()
                .find(|(d, _)| *d == depth)
                .map(|(_, n)| n)
                .ok_or("missing per-layer-keyed Arm A netlist for depth")?;
            for (si, &seed) in SEEDS.iter().enumerate() {
                let theta = seed_theta(seed);
                let coords = if arm == "armA_reversible" {
                    toggle_coordinates_layered_netlist(net, &probes[si], theta, depth)?
                } else {
                    toggle_coordinates(arm, &happy, &probes[si], theta, depth)
                };
                let res = summarize_toggle(coords, arm, depth, si, seed, theta)?;
                results.push(res);
            }
        }
    }
    let aggs = build_toggle_aggs(&results)?;
    {
        let arm_a20 = aggs
            .iter()
            .find(|a| a.arm == "armA_reversible" && a.depth == 20)
            .ok_or("missing Arm A L=20 aggregate for reference check")?;
        let geo = arm_a20
            .geometric_mean
            .as_ref()
            .ok_or("Arm A L=20 geometric mean undefined in reference check")?;
        let range = arm_a20
            .range
            .as_ref()
            .ok_or("Arm A L=20 range undefined in reference check")?;
        let geo_lo = geo.lo.to_sci(Round::Down);
        let geo_hi = geo.hi.to_sci(Round::Up);
        let range_lo = range.lo.to_sci(Round::Down);
        let range_hi = range.hi.to_sci(Round::Up);
        if geo_lo != REFERENCE_ARM_A_L20_GEO_LO
            || geo_hi != REFERENCE_ARM_A_L20_GEO_HI
            || range_lo != REFERENCE_ARM_A_L20_RANGE_LO
            || range_hi != REFERENCE_ARM_A_L20_RANGE_HI
        {
            return Err(format!(
                "Arm A L=20 netlist result differs from commit {REFERENCE_COMMIT}: geo={geo_lo}..{geo_hi} range=[{range_lo},{range_hi}]"
            ));
        }
    }
    for agg in &aggs {
        transcript(&format!(
            "TOGGLE_DEPTH arm={} depth={} coords={} top_count={} bottom_count={} zero_count_total={} zero_fraction_gt_half_all_seeds={} defined_seeds={} t1_t3_status={}",
            agg.arm,
            agg.depth,
            agg.coordinate_count,
            agg.top_count,
            agg.bottom_count,
            agg.zero_count_total,
            agg.zero_fraction_gt_half_all_seeds,
            agg.defined_count,
            if agg.geometric_mean.is_some() { "defined" } else { "undefined" }
        ));
    }

    let scores_text = toggle_scores_json(&results);
    let scores_sha_inmem = hex_bytes(&sha256::sha256(scores_text.as_bytes()));
    if scores_sha_inmem != REFERENCE_TOGGLE_SCORES_SHA256 {
        return Err(format!(
            "per-layer-keyed Arm A netlist scores differ from commit {REFERENCE_COMMIT}: {scores_sha_inmem} != {REFERENCE_TOGGLE_SCORES_SHA256}"
        ));
    }
    let scores_path = out_dir.join("toggle_scores.json");
    fs::write(&scores_path, &scores_text).map_err(|e| format!("write toggle_scores: {e}"))?;
    let scores_sha = sha_file(&scores_path)?;

    // Build summary.json
    let mut summary = String::new();
    summary.push_str("{\n");
    summary.push_str("\"schema\":\"orbit-rev.fisher-per-layer-toggle-summary/1\",\n");
    summary.push_str(&format!(
        "\"protocol\":{{\"width_bits\":64,\"key_bits\":64,\"probe_count_per_seed\":1000,\"seed_count\":5,\"depths\":{:?},\"arms\":[\"armA_reversible\",\"armB_irreversible\",\"armC_happy_gf2\"],\"coordinates_per_depth\":\"64*L\",\"top_1pct_count_rule\":\"ceil(n/100), max 1\",\"bottom_half_count_rule\":\"n/2\"}},\n",
        DEPTHS
    ));
    summary.push_str("\"method\":{\"arm_a_source\":\"per-layer-keyed .cy function with separate i64 key arguments theta_0..theta_{L-1} (64*L key bits total); gated with check/revcheck --tol 0/therm/rev_emit/prove/tools/verify_proof_c11 and evaluated from the lowered netlist\",\"forward_pass\":\"all L layers use the seed baseline theta\",\"perturbation\":\"exactly one key bit b in 0..63 toggled in exactly one layer l in 0..L-1\",\"score\":\"exact integer sum over 1000 probes of squared Hamming distance popcount(y1 xor y0)^2\",\"t1_t3\":\"T1 = mean of top ceil(n/100) scores, T3 = mean of bottom n/2 scores, outward-rounded 120-bit dyadic intervals; T3==0 records T1/T3 as undefined\",\"geometric_mean\":\"outward-rounded 120-bit interval fifth root of product of 5 seed T1/T3 intervals\"},\n");
    summary.push_str(&format!(
        "\"reference\":{{\"commit\":\"{}\",\"toggle_scores_sha256\":\"{}\",\"byte_exact_match\":true,\"arm_a_l20_geometric_mean_lo\":\"{}\",\"arm_a_l20_geometric_mean_hi\":\"{}\",\"arm_a_l20_range_lo\":\"{}\",\"arm_a_l20_range_hi\":\"{}\"}},\n",
        REFERENCE_COMMIT,
        REFERENCE_TOGGLE_SCORES_SHA256,
        REFERENCE_ARM_A_L20_GEO_LO,
        REFERENCE_ARM_A_L20_GEO_HI,
        REFERENCE_ARM_A_L20_RANGE_LO,
        REFERENCE_ARM_A_L20_RANGE_HI,
    ));
    summary.push_str(&format!(
        "\"happy_checks\":{{\"topology\":\"{}\",\"tensors\":6,\"boundary_qubits\":{},\"bulk_qubits\":{},\"stabilizer_generators\":{},\"stabilizer_rank\":{},\"gf2_encoder_rank\":{},\"gf2_encoding_matrix_rank\":{},\"affine_check\":1}},\n",
        TOPOLOGY,
        happy.boundary_pos.len(),
        happy.bulk_pos.len(),
        happy.gens.len(),
        happy.n,
        happy.encoder_rank,
        happy.h_rank,
    ));
    summary.push_str(&format!("\"gate_receipts\":{},\n", gate_receipts_json(&receipts)));
    summary.push_str("\"by_arm_depth\":[\n");
    for (ai, agg) in aggs.iter().enumerate() {
        if ai > 0 {
            summary.push_str(",\n");
        }
        summary.push_str(&format!(
            "{{\"arm\":\"{}\",\"depth\":{},\"coordinate_count\":{},\"top_count\":{},\"bottom_count\":{},\"defined_seed_count\":{},\"unknown_seed_count\":{},\"zero_count_total\":{},\"zero_count_by_seed\":{:?},\"zero_fraction_gt_half_all_seeds\":{},\"zero_fraction_gt_half_any_seed\":{},\"t1_t3_status\":\"{}\",\"geometric_mean\":{},\"range_min\":{},\"range_max\":{},\"range\":{},\"seeds\":[",
            agg.arm,
            agg.depth,
            agg.coordinate_count,
            agg.top_count,
            agg.bottom_count,
            agg.defined_count,
            SEEDS.len() - agg.defined_count,
            agg.zero_count_total,
            agg.zero_count_by_seed,
            agg.zero_fraction_gt_half_all_seeds,
            agg.zero_fraction_gt_half_any_seed,
            if agg.geometric_mean.is_some() { "defined" } else { "undefined" },
            opt_iv_json(&agg.geometric_mean),
            match &agg.range {
                Some(r) => Iv::point(r.lo.clone()).to_json_fields(),
                None => "null".to_string(),
            },
            match &agg.range {
                Some(r) => Iv::point(r.hi.clone()).to_json_fields(),
                None => "null".to_string(),
            },
            opt_iv_json(&agg.range),
        ));
        let sel: Vec<&ToggleSeedResult> = results
            .iter()
            .filter(|r| r.arm == agg.arm && r.depth == agg.depth)
            .collect();
        for (si, r) in sel.iter().enumerate() {
            if si > 0 {
                summary.push(',');
            }
            summary.push_str(&toggle_seed_compact_json(r));
        }
        summary.push_str("]}");
    }
    summary.push_str("\n],\n");
    summary.push_str("\"l20_report\":{\n");
    summary.push_str("\"reference_nikolai_nedovodin\":{\"armA_reversible\":\"6.21\",\"armB_irreversible\":\"undefined with >50% zeros from L=8 onward\",\"armC_happy_gf2\":\"4.96\"},\n");
    summary.push_str("\"arms\":[\n");
    for (ai, &arm) in TOGGLE_ARMS.iter().enumerate() {
        let agg = aggs
            .iter()
            .find(|a| a.arm == arm && a.depth == 20)
            .ok_or("missing L=20 toggle aggregate")?;
        if ai > 0 {
            summary.push_str(",\n");
        }
        summary.push_str(&format!(
            "{{\"arm\":\"{}\",\"depth\":20,\"coordinate_count\":{},\"top_count\":{},\"bottom_count\":{},\"defined_seed_count\":{},\"zero_count_total\":{},\"zero_count_by_seed\":{:?},\"zero_fraction_gt_half_all_seeds\":{},\"t1_t3_status\":\"{}\",\"geometric_mean\":{},\"range_min\":{},\"range_max\":{},\"range\":{}}}",
            arm,
            agg.coordinate_count,
            agg.top_count,
            agg.bottom_count,
            agg.defined_count,
            agg.zero_count_total,
            agg.zero_count_by_seed,
            agg.zero_fraction_gt_half_all_seeds,
            if agg.geometric_mean.is_some() { "defined" } else { "undefined" },
            opt_iv_json(&agg.geometric_mean),
            match &agg.range {
                Some(r) => Iv::point(r.lo.clone()).to_json_fields(),
                None => "null".to_string(),
            },
            match &agg.range {
                Some(r) => Iv::point(r.hi.clone()).to_json_fields(),
                None => "null".to_string(),
            },
            opt_iv_json(&agg.range),
        ));
    }
    summary.push_str("\n]},\n");
    let coyote_sha = sha_file(Path::new(coyote))?;
    let c11_sha = sha_file(Path::new(c11))?;
    let c11_src_sha = sha_file(Path::new("tools/verify_proof.c")).unwrap_or_else(|_| "missing".into());
    summary.push_str(&format!(
        "\"digests\":{{\"coyote_apple_binary\":\"{}\",\"coyote_apple_binary_path\":\"{}\",\"c11_checker_binary\":\"{}\",\"c11_checker_source\":\"{}\",\"probe_table\":\"{}\",\"full_toggle_scores_json\":\"{}\",\"netlists\":{{",
        coyote_sha,
        json_escape(coyote),
        c11_sha,
        c11_src_sha,
        probes_sha,
        scores_sha,
    ));
    for (i, r) in receipts.iter().enumerate() {
        if i > 0 {
            summary.push_str(",");
        }
        summary.push_str(&format!("\"L{}\":\"{}\"", r.depth, r.netlist_sha256));
    }
    summary.push_str("},\"proof_sha256\":{");
    for (i, r) in receipts.iter().enumerate() {
        if i > 0 {
            summary.push_str(",");
        }
        summary.push_str(&format!("\"L{}\":\"{}\"", r.depth, r.proof_sha256));
    }
    summary.push_str("}},\n");
    summary.push_str("\"source_control\":{\"python\":0,\"llvm\":0,\"clang\":0,\"xcode\":0,\"mlx\":0,\"coreml\":0,\"mps\":0,\"accelerate\":0,\"external_scientific_or_solver_libraries\":0,\"note\":\"Rust tool sources and .cy files only; standalone C11 checker is a pinned prebuilt binary and tools/verify_proof.c source; no compiler lowering internals are copied into this repository\"}\n");
    summary.push_str("}\n");
    let summary_path = out_dir.join("summary.json");
    fs::write(&summary_path, &summary).map_err(|e| format!("write toggle summary: {e}"))?;
    let summary_sha = sha_file(&summary_path)?;

    let receipts_json = format!(
        "{{\"schema\":\"orbit-rev.fisher-per-layer-toggle-receipts/1\",\"digests\":{{\"coyote_apple_binary_sha256\":\"{}\",\"c11_checker_binary_sha256\":\"{}\",\"c11_checker_source_sha256\":\"{}\",\"probe_table_sha256\":\"{}\",\"full_toggle_scores_json_sha256\":\"{}\",\"summary_json_sha256\":\"{}\",\"netlist_sha256\":{{{}}},\"proof_sha256\":{{{}}}}},\"law\":\"SHA256SUMS pins every emitted source, netlist, proof JSON, log, probe table, toggle score JSON, summary JSON, receipts JSON and README; one-byte tamper of a netlist, proof JSON, or toggle JSON must fail --verify-toggle-artifacts with non-zero exit\"}}\n",
        coyote_sha,
        c11_sha,
        c11_src_sha,
        probes_sha,
        scores_sha,
        summary_sha,
        receipts
            .iter()
            .map(|r| format!("\"L{}\":\"{}\"", r.depth, r.netlist_sha256))
            .collect::<Vec<_>>()
            .join(","),
        receipts
            .iter()
            .map(|r| format!("\"L{}\":\"{}\"", r.depth, r.proof_sha256))
            .collect::<Vec<_>>()
            .join(","),
    );
    fs::write(out_dir.join("receipts.json"), receipts_json)
        .map_err(|e| format!("write toggle receipts: {e}"))?;

    let readme = "Per-layer key flip sweep (toggle_distance, local)\n\
================================================\n\
Width W=64 bits, key bits=64 per layer, 5 pinned seeds, 1000 probes/seed.\n\
Depths L in [2, 3, 4, 6, 8, 12, 16, 20].\n\
Arm A is authored directly as a per-layer-keyed .cy function with distinct key\n\
arguments theta_0..theta_{L-1} (64*L key bits total).  Each source is gated by\n\
coyote-apple check, revcheck --tol 0 (max|Delta| 0.000000), therm (zero garbage,\n\
zero Landauer floor), rev_emit --json, prove (per-layer-keyed function, L=20\n\
monolithic proof), and tools/verify_proof_c11 before any toggle row.\n\
Arm A toggle scores are evaluated from the lowered per-layer-keyed netlist;\n\
Arms B and C use the exact Rust per-layer toggle evaluators.\n\
Unperturbed forward pass: all L layers use the seed baseline theta.\n\
Perturbation: exactly one key bit b in 0..63 in exactly one layer l in 0..L-1.\n\
Score per coordinate: exact integer sum over all 1000 probes of squared Hamming\n\
distance popcount(y1 xor y0)^2.  Total coordinates per config: 64*L.\n\
Sorted ascending: T1 = mean of top ceil(n/100) entries (min 1), T3 = mean of\n\
bottom n/2 entries, using outward-rounded 120-bit dyadic intervals.\n\
When T3 == 0, T1/T3 is recorded as undefined (no epsilon, no zero clamp), and\n\
exact zero-entry counts are recorded per arm, depth, and seed.\n\
Reference assertion: all 68160 coordinate scores are byte-exact against commit\n\
1a846d0 (toggle_scores.json SHA-256 pinned), including Arm A L=20 geometric\n\
mean interval 6.1952980487759742..6.1952980487759743 and range\n\
[5.8690145894313320, 6.5910781506761944].\n\
L=20 report: 5-seed geometric mean and [min, max] range per arm, plus reference\n\
Nikolai Nedovodin values (A 6.21, B undefined with >50% zeros from L=8 onward,\n\
C 4.96).\n\
Negative control: --verify-toggle-artifacts checks SHA256SUMS, receipts, proofs;\n\
one-byte tamper of a netlist, proof JSON, or toggle JSON exits non-zero.\n";
    fs::write(out_dir.join("README.txt"), readme).map_err(|e| format!("write toggle README: {e}"))?;

    let listed = write_file_hash_manifest(&out_dir)?;
    for &arm in TOGGLE_ARMS.iter() {
        let agg = aggs
            .iter()
            .find(|a| a.arm == arm && a.depth == 20)
            .ok_or("missing L=20 aggregate for report")?;
        match &agg.geometric_mean {
            Some(g) => {
                let r = agg.range.as_ref().unwrap();
                println!(
                    "TOGGLE_L20 arm={} status=defined geometric_mean_lo={} geometric_mean_hi={} range_min_lo={} range_max_hi={} zero_count_total={} zeros_gt_half_all_seeds={} reference={}",
                    arm,
                    g.lo.to_sci(Round::Down),
                    g.hi.to_sci(Round::Up),
                    r.lo.to_sci(Round::Down),
                    r.hi.to_sci(Round::Up),
                    agg.zero_count_total,
                    agg.zero_fraction_gt_half_all_seeds,
                    match arm {
                        "armA_reversible" => "6.21",
                        "armB_irreversible" => "undefined",
                        _ => "4.96",
                    }
                );
            }
            None => {
                println!(
                    "TOGGLE_L20 arm={} status=undefined geometric_mean=undefined range=undefined zero_count_total={} zeros_gt_half_all_seeds={} reference={}",
                    arm,
                    agg.zero_count_total,
                    agg.zero_fraction_gt_half_all_seeds,
                    match arm {
                        "armA_reversible" => "6.21",
                        "armB_irreversible" => "undefined with >50% zeros from L=8 onward",
                        _ => "4.96",
                    }
                );
            }
        }
    }
    println!(
        "PASS per_layer_toggle artifacts={} files={} probes_sha256={} scores_sha256={} summary_sha256={}",
        out_dir.display(),
        listed.len() + 1,
        probes_sha,
        scores_sha,
        summary_sha
    );
    Ok(())
}

fn main() {
    if let Err(e) = real_main() {
        eprintln!("FISHER_EXPERIMENT FAIL: {e}");
        std::process::exit(1);
    }
}

fn real_main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut mode_verify: Option<PathBuf> = None;
    let mut mode_verify_toggle: Option<PathBuf> = None;
    let mut mode_verify_deep: Option<PathBuf> = None;
    let mut mode_verify_rust_deep: Option<PathBuf> = None;
    let mut mode_export_blind: Option<PathBuf> = None;
    let mut out_dir = PathBuf::from("artifacts/fisher_bijection_vs_degeneracy");
    let mut toggle_out = PathBuf::from("artifacts/per_layer_toggle_check");
    let mut deep_out = PathBuf::from("artifacts/deep_extension_check");
    let mut rust_deep_out = PathBuf::from("artifacts/deep_extension_check_rust");
    let mut toggle_only = false;
    let mut deep_only = false;
    let mut rust_deep_only = false;
    let mut original_only = false;
    let mut coyote = std::env::var("COYOTE").unwrap_or_else(|_| {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        format!("{home}/coyote-apple/target/release/coyote-apple")
    });
    let mut c11 = "tools/verify_proof_c11".to_string();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--verify-artifacts" => {
                i += 1;
                mode_verify = Some(PathBuf::from(args.get(i).ok_or("missing verify dir")?));
            }
            "--verify-toggle-artifacts" => {
                i += 1;
                mode_verify_toggle =
                    Some(PathBuf::from(args.get(i).ok_or("missing verify toggle dir")?));
            }
            "--out" => {
                i += 1;
                out_dir = PathBuf::from(args.get(i).ok_or("missing out dir")?);
            }
            "--toggle-out" => {
                i += 1;
                toggle_out = PathBuf::from(args.get(i).ok_or("missing toggle out dir")?);
            }
            "--deep-out" => {
                i += 1;
                deep_out = PathBuf::from(args.get(i).ok_or("missing deep out dir")?);
            }
            "--verify-deep-extension-artifacts" => {
                i += 1;
                mode_verify_deep =
                    Some(PathBuf::from(args.get(i).ok_or("missing verify deep dir")?));
            }
            "--rust-deep-out" => {
                i += 1;
                rust_deep_out = PathBuf::from(args.get(i).ok_or("missing rust deep out dir")?);
            }
            "--verify-rust-deep-extension-artifacts" => {
                i += 1;
                mode_verify_rust_deep =
                    Some(PathBuf::from(args.get(i).ok_or("missing verify rust deep dir")?));
            }
            "--export-blind-review" => {
                i += 1;
                mode_export_blind =
                    Some(PathBuf::from(args.get(i).ok_or("missing export dir")?));
            }
            "--toggle-only" => {
                toggle_only = true;
            }
            "--deep-extension-only" => {
                deep_only = true;
            }
            "--rust-deep-extension-only" | "--rust-deep-test" => {
                rust_deep_only = true;
            }
            "--original-only" => {
                original_only = true;
            }
            "--coyote" => {
                i += 1;
                coyote = args.get(i).ok_or("missing coyote path")?.clone();
            }
            "--c11-checker" => {
                i += 1;
                c11 = args.get(i).ok_or("missing c11 path")?.clone();
            }
            other => return Err(format!("unknown argument {other}")),
        }
        i += 1;
    }
    if let Some(dir) = mode_export_blind {
        return deep_extension::export_blind_review(&dir);
    }
    if let Some(dir) = mode_verify_deep {
        return deep_extension::verify_deep_extension(&dir, &c11);
    }
    if let Some(dir) = mode_verify_rust_deep {
        return deep_extension::verify_rust_deep_extension(&dir);
    }
    if let Some(dir) = mode_verify {
        return verify_artifacts(&dir);
    }
    if let Some(dir) = mode_verify_toggle {
        return verify_toggle_artifacts(&dir);
    }
    if rust_deep_only {
        return deep_extension::run_rust_deep_extension(rust_deep_out);
    }
    if !Path::new(&coyote).exists() {
        return Err(format!("coyote binary not found: {coyote}"));
    }
    if !Path::new(&c11).exists() {
        return Err(format!("C11 checker binary not found: {c11}"));
    }
    if deep_only {
        return deep_extension::run_deep_extension(deep_out, &coyote, &c11);
    }
    if toggle_only {
        return run_toggle_experiment(toggle_out, &coyote, &c11);
    }
    if out_dir.exists() {
        fs::remove_dir_all(&out_dir).map_err(|e| format!("clean out dir: {e}"))?;
    }
    fs::create_dir_all(&out_dir).map_err(|e| format!("mkdir out: {e}"))?;
    let out_dir = fs::canonicalize(&out_dir).map_err(|e| e.to_string())?;
    let transcript = |s: &str| {
        println!("{s}");
    };

    let happy = build_happy_network()?;
    if !happy.affine_check(seed_theta(SEEDS[0]), DEPTHS[DEPTHS.len() - 1]) {
        return Err("HaPPY GF(2) affine self-check failed".into());
    }
    transcript(&format!(
        "HAPPY_EXACT network_tensors=6 boundary_qubits={} bulk_qubits={} stabilizer_generators={} rank={} encoder_rank={} h_rank={} affine_ok=1 topology={}",
        happy.boundary_pos.len(),
        happy.bulk_pos.len(),
        happy.gens.len(),
        happy.n,
        happy.encoder_rank,
        happy.h_rank,
        TOPOLOGY
    ));

    let probes = build_probes();
    let probe_path = out_dir.join("probes.tsv");
    write_probe_table(&probe_path, &probes)?;
    let probes_sha = sha_file(&probe_path)?;

    // Fail-closed: prove/verify every Arm A kernel before any Fisher row.
    let mut receipts = Vec::new();
    let mut nets: Vec<(usize, Netlist)> = Vec::new();
    for &depth in DEPTHS.iter() {
        let (rec, net) = gate_pipeline(&out_dir, depth, &coyote, &c11, &transcript)?;
        receipts.push(rec);
        nets.push((depth, net));
    }
    transcript("FAIL_CLOSED Arm A revcheck/therm/rev_emit/prove/C11 all PASS before Fisher rows");

    // Write Arm B .cy audit sources and check coyote syntax.
    for &depth in DEPTHS.iter() {
        let bsrc = gen_arm_b_source(depth);
        let bpath = out_dir.join("sources").join(format!("armB_L{depth}.cy"));
        fs::write(&bpath, &bsrc).map_err(|e| format!("write armB source: {e}"))?;
        let (ok, so, se) = run_cmd(
            &coyote,
            &["check".into(), bpath.to_string_lossy().to_string()],
        )?;
        write_log(
            &out_dir.join("logs").join(format!("armB_L{depth}.check.log")),
            &format!("STDOUT:\n{so}\nSTDERR:\n{se}"),
        )?;
        if !ok {
            return Err(format!("Arm B .cy check failed L={depth}: {so} {se}"));
        }
    }

    let factor = make_factor();
    let ln3 = ln_point(&Dyadic::from_i128(3));
    let ln3_sq = ln3.square();
    let controls = ["matched_depth", "matched_emitted_gate_count"];
    let arms = ["armA_reversible", "armB_irreversible", "armC_happy_gf2"];

    // Avoid recomputing Arm A for the two controls; cache by (depth, seed).
    let mut rows: Vec<ConfigRow> = Vec::new();
    let mut a_cache: Vec<Vec<Option<(FisherRaw, Vec<DiagEntry>, SummaryMetrics)>>> = Vec::new();
    for &_depth in DEPTHS.iter() {
        a_cache.push((0..SEEDS.len()).map(|_| None).collect());
    }
    let mut total_b_collisions: u64 = 0;
    let mut per_depth_b_collisions = vec![0u64; DEPTHS.len()];

    for (di, &depth) in DEPTHS.iter().enumerate() {
        let net = &nets[di].1;
        let g_a = net.coyote_gate_count;
        let steps_target = ((g_a as usize + 64) / 128).max(1);
        for (si, &seed) in SEEDS.iter().enumerate() {
            let theta = seed_theta(seed);
            let ps = &probes[si];
            // Arm A (same kernel for both controls)
            let raw_a = fisher_a_netlist_main(net, ps, theta, depth)?;
            if raw_a.collision_count != 0 {
                return Err(format!("Arm A reversible collision at L={depth} seed={si}"));
            }
            let (entries_a, metrics_a) = summarize_raw(&raw_a, &factor)?;
            a_cache[di][si] = Some((raw_a, entries_a, metrics_a));
            for &control in controls.iter() {
                let steps = depth;
                let (raw, entries, metrics) = {
                    let c = a_cache[di][si].as_ref().unwrap();
                    (FisherRaw { d2_sums: c.0.d2_sums.clone(), collision_count: c.0.collision_count, distinct_outputs: c.0.distinct_outputs },
                     c.1.clone(), c.2.clone())
                };
                rows.push(ConfigRow {
                    control,
                    arm: "armA_reversible",
                    depth,
                    seed_index: si,
                    seed,
                    theta,
                    steps,
                    raw,
                    entries,
                    metrics,
                    emitted_target: g_a,
                    actual_gate_budget: 2 * W as i64 * steps as i64, // parameterized word gates
                    gate_count_residual_bits: 0,
                    gf2_rank: None,
                });
            }
            for &control in controls.iter() {
                let steps = if control == "matched_depth" { depth } else { steps_target };
                let actual_budget = 2 * W as i64 * steps as i64;
                let residual = if control == "matched_emitted_gate_count" {
                    (actual_budget - g_a).abs()
                } else {
                    0
                };
                if control == "matched_emitted_gate_count" && residual > W as i64 {
                    return Err(format!("gate-count control residual too large: {residual}"));
                }
                // Arm B
                let raw_b = fisher_b(ps, theta, steps);
                total_b_collisions += raw_b.collision_count;
                per_depth_b_collisions[di] += raw_b.collision_count;
                let (entries_b, metrics_b) = summarize_raw(&raw_b, &factor)?;
                rows.push(ConfigRow {
                    control,
                    arm: "armB_irreversible",
                    depth,
                    seed_index: si,
                    seed,
                    theta,
                    steps,
                    raw: raw_b,
                    entries: entries_b,
                    metrics: metrics_b,
                    emitted_target: g_a,
                    actual_gate_budget: actual_budget,
                    gate_count_residual_bits: residual,
                    gf2_rank: None,
                });
                // Arm C
                let raw_c = fisher_c(&happy, ps, theta, steps);
                let (entries_c, metrics_c) = summarize_raw(&raw_c, &factor)?;
                let x0 = ps[0];
                let y0 = happy.eval(x0, theta, steps);
                let rank_c = {
                    // Rank of the linear part of the affine GF(2) stack at this theta:
                    // F(x) = L x ^ c; columns are F(e_j) ^ F(0).
                    let f0 = happy.eval(0, theta, steps);
                    let mut cols = Vec::new();
                    for j in 0..64 {
                        cols.push(happy.eval(1u64 << j, theta, steps) ^ f0);
                    }
                    let _ = (x0, y0);
                    Some(rank_masks(&cols))
                };
                rows.push(ConfigRow {
                    control,
                    arm: "armC_happy_gf2",
                    depth,
                    seed_index: si,
                    seed,
                    theta,
                    steps,
                    raw: raw_c,
                    entries: entries_c,
                    metrics: metrics_c,
                    emitted_target: g_a,
                    actual_gate_budget: actual_budget,
                    gate_count_residual_bits: residual,
                    gf2_rank: rank_c,
                });
            }
        }
    }
    if total_b_collisions == 0 {
        return Err("Arm B irreversible control has collision_count == 0; fail-closed".into());
    }
    for (di, &c) in per_depth_b_collisions.iter().enumerate() {
        if c == 0 {
            return Err(format!("Arm B collision_count == 0 at depth {}", DEPTHS[di]));
        }
    }
    transcript(&format!(
        "ARM_B_COLLISIONS total={} per_depth={:?} (verified non-bijective)",
        total_b_collisions, per_depth_b_collisions
    ));

    // Build full diagonals.json
    let mut full = String::new();
    full.push_str("{\n");
    full.push_str("\"schema\":\"orbit-rev.fisher-bijection-vs-degeneracy/1\",\n");
    full.push_str("\"width_bits\":64,\"parameter_count\":64,\"probe_count_per_seed\":1000,\"seed_count\":5,\n");
    full.push_str(&format!("\"depths\":{:?},\n", DEPTHS));
    full.push_str("\"controls\":[\"matched_depth\",\"matched_emitted_gate_count\"],\n");
    full.push_str("\"arms\":[\"armA_reversible\",\"armB_irreversible\",\"armC_happy_gf2\"],\n");
    full.push_str("\"tier_partition\":{\"tier3_bottom_50pct\":32,\"tier2_middle_49pct\":31,\"tier1_top_1pct\":1},\n");
    full.push_str(&format!("\"fisher_definition\":\"F_ii = (1/M) sum_m popcount(delta_i(x_m))^2 * (1 + (ln 3)^2); delta_i = y(theta xor e_i,x) xor y(theta,x); fixed binary symmetric readout head p(match)=3/4,p(mismatch)=1/4; score_i = popcount(delta_i)*ln(3)\",\n"));
    full.push_str("\"configs\":[\n");
    for (ri, r) in rows.iter().enumerate() {
        if ri > 0 {
            full.push_str(",\n");
        }
        full.push_str(&format!(
            "{{\"control\":\"{}\",\"arm\":\"{}\",\"depth\":{},\"seed_index\":{},\"seed\":\"{}\",\"theta\":\"{}\",\"effective_steps\":{},\"emitted_gate_count_target\":{},\"parameterized_gate_budget\":{},\"gate_count_residual_bits\":{},\"gf2_linear_rank\":{},\"collision_count\":{},\"distinct_outputs\":{},\"diagonal_sorted\":{},\"summary\":{}}}",
            r.control,
            r.arm,
            r.depth,
            r.seed_index,
            hex64(r.seed),
            hex64(r.theta),
            r.steps,
            r.emitted_target,
            r.actual_gate_budget,
            r.gate_count_residual_bits,
            match r.gf2_rank { Some(x) => x.to_string(), None => "null".into() },
            r.raw.collision_count,
            r.raw.distinct_outputs,
            entries_json(&r.entries),
            metrics_json(&r.metrics),
        ));
    }
    full.push_str("\n]\n}\n");
    let full_path = out_dir.join("diagonals.json");
    fs::write(&full_path, &full).map_err(|e| format!("write diagonals: {e}"))?;
    let full_sha = sha_file(&full_path)?;

    // Aggregate per arm/control/depth across seeds
    #[derive(Clone)]
    struct DepthAgg {
        ratio_mean: Iv,
        log_mean: Iv,
        gini_mean: Iv,
        top1_mean: Iv,
        effrank_mean: Iv,
        collision_sum: u64,
        gf2_rank_min: Option<usize>,
        gf2_rank_max: Option<usize>,
    }
    let mut aggs: Vec<(&'static str, &'static str, usize, DepthAgg)> = Vec::new();
    for &control in controls.iter() {
        for &arm in arms.iter() {
            for &depth in DEPTHS.iter() {
                let sel: Vec<&ConfigRow> = rows
                    .iter()
                    .filter(|r| r.control == control && r.arm == arm && r.depth == depth)
                    .collect();
                if sel.len() != SEEDS.len() {
                    return Err("missing seed rows in aggregation".into());
                }
                let mean_iv = |f: &dyn Fn(&ConfigRow) -> &Iv| -> Iv {
                    let mut s = Iv::zero();
                    for r in &sel {
                        s = s.add(f(r));
                    }
                    s.div_small(SEEDS.len() as u32)
                };
                let ratio_mean = mean_iv(&|r| &r.metrics.ratio);
                let log_mean = mean_iv(&|r| &r.metrics.log_ratio);
                let gini_mean = mean_iv(&|r| &r.metrics.gini);
                let top1_mean = mean_iv(&|r| &r.metrics.top1_mass);
                let effrank_mean = mean_iv(&|r| &r.metrics.eff_rank);
                let collision_sum = sel.iter().map(|r| r.raw.collision_count).sum();
                let ranks: Vec<usize> = sel.iter().filter_map(|r| r.gf2_rank).collect();
                let gf2_rank_min = if ranks.is_empty() { None } else { Some(*ranks.iter().min().unwrap()) };
                let gf2_rank_max = if ranks.is_empty() { None } else { Some(*ranks.iter().max().unwrap()) };
                aggs.push((
                    control,
                    arm,
                    depth,
                    DepthAgg {
                        ratio_mean,
                        log_mean,
                        gini_mean,
                        top1_mean,
                        effrank_mean,
                        collision_sum,
                        gf2_rank_min,
                        gf2_rank_max,
                    },
                ));
            }
        }
    }

    // Regressions per arm/control
    struct RegOut {
        control: &'static str,
        arm: &'static str,
        reg: Regression,
        xs_used: Vec<Iv>,
        ys_used: Vec<Iv>,
    }
    let mut regs = Vec::new();
    for &control in controls.iter() {
        for &arm in arms.iter() {
            let mut xs = Vec::new();
            let mut ys = Vec::new();
            for &depth in DEPTHS.iter() {
                let a = aggs
                    .iter()
                    .find(|(c, a, d, _)| *c == control && *a == arm && *d == depth)
                    .ok_or("agg missing for regression")?;
                xs.push(sqrt_int(depth as u64));
                ys.push(a.3.log_mean.clone());
            }
            let reg = linreg(&xs, &ys);
            regs.push(RegOut { control, arm, reg, xs_used: xs, ys_used: ys });
        }
    }

    let scalar_threshold_status = |iv: &Iv| classify_threshold(iv);
    let scaling_verdict = |r2: &Iv, slope: &Iv| -> &'static str {
        let r2_lo = r2.lo.to_f64();
        let s_lo = slope.lo.to_f64();
        let s_hi = slope.hi.to_f64();
        if r2_lo >= 0.90 && s_lo > 0.0 {
            "consistent_with_positive_sqrt_L_linear_scaling"
        } else if s_hi <= 0.0 {
            "flat_or_nonpositive_slope"
        } else if r2.hi.to_f64() < 0.50 {
            "weak_or_refuted_linear_fit"
        } else {
            "inconclusive"
        }
    };

    let mut summary = String::new();
    summary.push_str("{\n");
    summary.push_str("\"schema\":\"orbit-rev.fisher-summary/1\",\n");
    summary.push_str(&format!(
        "\"protocol\":{{\"depths\":{:?},\"width_bits\":64,\"parameter_count\":64,\"seed_count\":5,\"probes_per_seed\":1000,\"controls\":[\"matched_depth\",\"matched_emitted_gate_count\"],\"arms\":[\"armA_reversible\",\"armB_irreversible\",\"armC_happy_gf2\"],\"threshold\":100,\"tier_sizes\":{{\"tier3\":32,\"tier2\":31,\"tier1\":1}}}},\n",
        DEPTHS
    ));
    summary.push_str(&format!(
        "\"method\":{{\"fisher\":\"exact integer delta_sq_sum with outward-rounded 120-bit dyadic interval factor (1+(ln 3)^2)/M\",\"delta\":\"delta_i(x_m)=y(theta xor e_i,x_m) xor y(theta,x_m), exact 64-bit XOR\",\"readout_head\":\"fixed independent binary symmetric readout p(match)=3/4, p(mismatch)=1/4; score_i=popcount(delta_i)*ln 3\",\"regression\":\"OLS of mean_seed log(T1/T3) on sqrt(L), outward-rounded dyadic intervals\",\"gate_count_control\":\"matched_emitted_gate_count repeats parameterized word gates so 2*W*steps matches Arm A rev_emit netlist gate count within <= W bits\",\"happy\":\"exact GF(2) HaPPY star patch ported from hologram-rev (6 perfect tensors, 20 boundary, 6 bulk, 26 stabilizers; bulk encoder rank and 64x64 GF(2) encoding matrix certified)\"}},\n"
    ));
    summary.push_str(&format!(
        "\"happy_checks\":{{\"topology\":\"{}\",\"tensors\":6,\"boundary_qubits\":{},\"bulk_qubits\":{},\"stabilizer_generators\":{},\"stabilizer_rank\":{},\"gf2_encoder_rank\":{},\"gf2_encoding_matrix_rank\":{},\"affine_check\":1,\"collision_count_total\":{}}},\n",
        TOPOLOGY,
        happy.boundary_pos.len(),
        happy.bulk_pos.len(),
        happy.gens.len(),
        happy.n,
        happy.encoder_rank,
        happy.h_rank,
        rows.iter().filter(|r| r.arm == "armC_happy_gf2").map(|r| r.raw.collision_count).sum::<u64>(),
    ));
    summary.push_str(&format!(
        "\"arm_b_collision_total\":{},\"arm_b_collision_per_depth\":{:?},\n",
        total_b_collisions, per_depth_b_collisions
    ));
    let _ = &ln3_sq;
    summary.push_str(&format!("\"ln3_interval\":{},\n", ln3.to_json_fields()));
    summary.push_str("\"by_arm_control\":[\n");
    let mut first = true;
    for &control in controls.iter() {
        for &arm in arms.iter() {
            if !first {
                summary.push_str(",\n");
            }
            first = false;
            summary.push_str(&format!(
                "{{\"control\":\"{}\",\"arm\":\"{}\",\"depths\":[",
                control, arm
            ));
            for (di, &depth) in DEPTHS.iter().enumerate() {
                if di > 0 {
                    summary.push_str(",");
                }
                let a = aggs
                    .iter()
                    .find(|(c, a, d, _)| *c == control && *a == arm && *d == depth)
                    .unwrap()
                    .3
                    .clone();
                summary.push_str(&format!(
                    "{{\"depth\":{},\"t1_t3_mean_over_seeds\":{},\"t1_t3_threshold_status\":\"{}\",\"log_t1_t3_mean\":{},\"gini_mean\":{},\"top1_mass_mean\":{},\"effective_rank_mean\":{},\"collision_count_sum_seeds\":{},\"gf2_linear_rank_min\":{},\"gf2_linear_rank_max\":{}}}",
                    depth,
                    a.ratio_mean.to_json_fields(),
                    scalar_threshold_status(&a.ratio_mean),
                    a.log_mean.to_json_fields(),
                    a.gini_mean.to_json_fields(),
                    a.top1_mean.to_json_fields(),
                    a.effrank_mean.to_json_fields(),
                    a.collision_sum,
                    match a.gf2_rank_min { Some(x) => x.to_string(), None => "null".into() },
                    match a.gf2_rank_max { Some(x) => x.to_string(), None => "null".into() },
                ));
            }
            let ro = regs.iter().find(|r| r.control == control && r.arm == arm).unwrap();
            let depth_clears: Vec<bool> = DEPTHS
                .iter()
                .map(|&d| {
                    let a = aggs
                        .iter()
                        .find(|(c, a, dd, _)| *c == control && *a == arm && *dd == d)
                        .unwrap();
                    a.3.ratio_mean.lo.cmp_val(&Iv::from_i128(THRESHOLD).lo) == Ordering::Greater
                })
                .collect();
            summary.push_str(&format!(
                "],\"threshold_analysis\":{{\"clears_gt_100_at_any_depth\":{},\"clears_gt_100_at_all_depths\":{},\"per_depth_clears\":{:?},\"plain_report\":\"{}\"}},\"sqrt_L_scaling\":{{\"slope\":{},\"intercept\":{},\"r2\":{},\"sxx\":{},\"syy\":{},\"sxy\":{},\"slope_interval_positive\":{},\"slope_interval_zero_or_negative\":{},\"r2_ge_0_90_lower_bound\":{},\"verdict\":\"{}\"}}}}",
                depth_clears.iter().any(|&x| x),
                depth_clears.iter().all(|&x| x),
                depth_clears,
                if depth_clears.iter().any(|&x| x) { "clears T1/T3 > 100 at least one depth" } else { "does not clear T1/T3 > 100 at any depth" },
                ro.reg.slope.to_json_fields(),
                ro.reg.intercept.to_json_fields(),
                ro.reg.r2.to_json_fields(),
                ro.reg.sxx.to_json_fields(),
                ro.reg.syy.to_json_fields(),
                ro.reg.sxy.to_json_fields(),
                ro.reg.slope.lo.cmp_val(&Dyadic::from_i128(0)) == Ordering::Greater,
                ro.reg.slope.hi.cmp_val(&Dyadic::from_i128(0)) != Ordering::Greater,
                ro.reg.r2.lo.to_f64() >= 0.90,
                scaling_verdict(&ro.reg.r2, &ro.reg.slope),
            ));
        }
    }
    summary.push_str("\n],\n");

    // Gate receipts and digests
    summary.push_str("\"gate_receipts\":[\n");
    for (i, r) in receipts.iter().enumerate() {
        if i > 0 {
            summary.push_str(",\n");
        }
        summary.push_str(&format!(
            "{{\"depth\":{},\"source\":\"{}\",\"source_sha256\":\"{}\",\"netlist\":\"{}\",\"netlist_sha256\":\"{}\",\"coyote_netlist_sha256\":\"{}\",\"wires\":{},\"bits\":{},\"gates\":{},\"cnot\":{},\"toffoli\":{},\"not\":{},\"revcheck_pass\":{},\"max_diff_zero\":{},\"garbage_bits_max\":{},\"landauer_floor_joules\":{},\"therm_garbage_bits\":{},\"therm_landauer_floor_joules\":{},\"therm_verdict_pass\":{},\"prove_pass\":{},\"prove_equiv_forward\":{},\"prove_reversing_restores_every_wire\":{},\"proof_sha256\":\"{}\",\"c11_verify_pass\":{}}}",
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
            r.prove_pass,
            r.prove_equiv_forward,
            r.prove_reversing,
            r.proof_sha256,
            r.c11_pass,
        ));
    }
    summary.push_str("\n],\n");
    let coyote_sha = sha_file(Path::new(&coyote))?;
    let c11_sha = sha_file(Path::new(&c11))?;
    summary.push_str(&format!(
        "\"digests\":{{\"coyote_apple_binary\":\"{}\",\"coyote_apple_binary_path\":\"{}\",\"c11_checker_binary\":\"{}\",\"c11_checker_source\":\"{}\",\"probe_table\":\"{}\",\"full_diagonals_json\":\"{}\",\"netlists\":{{",
        coyote_sha,
        json_escape(&coyote),
        c11_sha,
        sha_file(Path::new("tools/verify_proof.c")).unwrap_or_else(|_| "missing".into()),
        probes_sha,
        full_sha,
    ));
    for (i, r) in receipts.iter().enumerate() {
        if i > 0 {
            summary.push_str(",");
        }
        summary.push_str(&format!("\"L{}\":\"{}\"", r.depth, r.netlist_sha256));
    }
    summary.push_str("}},\n");
    summary.push_str(&format!(
        "\"source_control\":{{\"python\":0,\"llvm\":0,\"clang\":0,\"xcode\":0,\"mlx\":0,\"coreml\":0,\"mps\":0,\"accelerate\":0,\"external_scientific_or_solver_libraries\":0,\"note\":\"Rust tool sources and .cy files only; standalone C11 checker is a pinned prebuilt binary and tools/verify_proof.c source; no compiler is invoked by this experiment\"}}\n"
    ));
    summary.push_str("}\n");
    let summary_path = out_dir.join("summary.json");
    fs::write(&summary_path, &summary).map_err(|e| format!("write summary: {e}"))?;
    let summary_sha = sha_file(&summary_path)?;

    let receipts_json = format!(
        "{{\"schema\":\"orbit-rev.fisher-receipts/1\",\"digests\":{{\"coyote_apple_binary_sha256\":\"{}\",\"c11_checker_binary_sha256\":\"{}\",\"c11_checker_source_sha256\":\"{}\",\"probe_table_sha256\":\"{}\",\"full_diagonals_json_sha256\":\"{}\",\"summary_json_sha256\":\"{}\",\"netlist_sha256\":{{{}}}}},\"law\":\"SHA256SUMS pins every emitted source, netlist, log, probe table, Fisher diagonal JSON, summary JSON, receipts JSON and README; one-byte tamper of netlist or Fisher JSON must fail --verify-artifacts with non-zero exit\"}}\n",
        coyote_sha,
        c11_sha,
        sha_file(Path::new("tools/verify_proof.c")).unwrap_or_else(|_| "missing".into()),
        probes_sha,
        full_sha,
        summary_sha,
        receipts
            .iter()
            .map(|r| format!("\"L{}\":\"{}\"", r.depth, r.netlist_sha256))
            .collect::<Vec<_>>()
            .join(","),
    );
    fs::write(out_dir.join("receipts.json"), receipts_json).map_err(|e| format!("write receipts: {e}"))?;

    let readme = format!(
        "Fisher bijection-vs-degeneracy experiment\n\
         ========================================\n\
         Width W=64 bits, parameter count P=64, 5 pinned seeds, 1000 probes/seed.\n\
         Depths L in {:?}.\n\
         Controls: matched_depth (same L and 2L parameterized word gates) and\n\
         matched_emitted_gate_count (Arm B/C repeat parameterized word gates so\n\
         2*W*steps matches Arm A rev_emit netlist gate count within <= W bits).\n\
         Arms: A reversible .cy NOT/CNOT/Toffoli-lowered stack (rev fn);\n\
         B irreversible AND/XOR stack; C exact GF(2) HaPPY pentagon star-patch\n\
         encoding layer stack (ported from hologram-rev happy_qec.rs).\n\
         Fisher: F_ii = mean_m popcount(delta_i(x_m))^2 * (1+(ln 3)^2), with exact\n\
         integer delta popcounts and outward-rounded 120-bit dyadic intervals.\n\
         Tiers: bottom 50%=32 (Tier 3), middle 49%=31 (Tier 2), top 1%=1 (Tier 1).\n\
         Gate receipts: Arm A checked with revcheck --tol 0, therm, prove, and the\n\
         pinned standalone C11 checker tools/verify_proof_c11 before Fisher rows.\n\
         Negative control: --verify-artifacts checks SHA256SUMS and receipts; one-byte\n\
         tamper of a netlist or Fisher JSON exits non-zero.\n",
        DEPTHS
    );
    fs::write(out_dir.join("README.txt"), readme).map_err(|e| format!("write README: {e}"))?;

    let listed = write_file_hash_manifest(&out_dir)?;
    // Print a compact plain report from the summary data.
    for &control in controls.iter() {
        for &arm in arms.iter() {
            let ro = regs.iter().find(|r| r.control == control && r.arm == arm).unwrap();
            let clears: Vec<(usize, bool)> = DEPTHS
                .iter()
                .map(|&d| {
                    let a = aggs
                        .iter()
                        .find(|(c, a, dd, _)| *c == control && *a == arm && *dd == d)
                        .unwrap();
                    (d, a.3.ratio_mean.lo.cmp_val(&Iv::from_i128(THRESHOLD).lo) == Ordering::Greater)
                })
                .collect();
            println!(
                "RESULT control={} arm={} clears_gt_100_any={} clears_gt_100_all={} slope_f64={:.6e} r2_f64={:.6} scaling={}",
                control,
                arm,
                clears.iter().any(|&(_, b)| b),
                clears.iter().all(|&(_, b)| b),
                ro.reg.slope.lo.to_f64(),
                ro.reg.r2.lo.to_f64(),
                scaling_verdict(&ro.reg.r2, &ro.reg.slope),
            );
        }
    }
    println!(
        "PASS fisher_experiment artifacts={} files={} probes_sha256={} full_sha256={} summary_sha256={}",
        out_dir.display(),
        listed.len() + 1,
        probes_sha,
        full_sha,
        summary_sha
    );
    if !original_only {
        run_toggle_experiment(toggle_out, &coyote, &c11)?;
        deep_extension::run_deep_extension(deep_out, &coyote, &c11)?;
    }
    Ok(())
}
